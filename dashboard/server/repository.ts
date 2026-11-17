import pg from "pg";
import type { PoolClient } from "pg";
import type { Operation, Portfolio, Position, Valuation } from "./types.js";

export const reasons: Record<string, string> = {
  PENDING: "En attente de l’échéance et de prix disponibles.",
  FILLED: "Opération virtuelle exécutée par le moteur paper.",
  SKIPPED_INVALID_SOURCE: "Quantité, montant ou décimales source invalides.",
  SKIPPED_NOT_TARGET_OWNER:
    "Le propriétaire ne figure pas parmi les wallets suivis.",
  SKIPPED_OUT_OF_ORDER:
    "Slot antérieur au dernier événement traité pour cette position.",
  SKIPPED_UNKNOWN_INVENTORY:
    "Inventaire complet du trader inconnu ou invalidé : proportion de vente indéterminable.",
  SKIPPED_UNPRICED:
    "Prix requis absent, périmé, futur ou récupéré avant l’échéance. Aucun débit.",
  SKIPPED_POSITION_LIMIT: "Limite globale de positions ouvertes atteinte.",
  SKIPPED_INSUFFICIENT_BALANCE:
    "Solde virtuel insuffisant pour le notionnel et les frais.",
  SKIPPED_DUST: "Quantité ou recette trop faible après arrondi conservateur.",
  SKIPPED_NO_POSITION: "Aucune quantité virtuelle détenue pour cette vente.",
};
export interface Filters {
  limit: number;
  offset: number;
  wallet?: string;
  mint?: string;
  status?: string;
  side?: string;
  state?: string;
  from?: string;
  to?: string;
}
export class Repository {
  readonly pool: pg.Pool;
  readonly schema: string;
  constructor(url: string, schema: string) {
    if (!/^[a-z_][a-z0-9_]*$/.test(schema))
      throw new Error("Invalid dashboard schema");
    this.schema = `"${schema}"`;
    this.pool = new pg.Pool({
      connectionString: url,
      max: 3,
      connectionTimeoutMillis: 3000,
      idleTimeoutMillis: 10000,
      statement_timeout: 5000,
      options: "-c default_transaction_read_only=on",
      application_name: "paper-dashboard",
    });
    this.pool.on("error", () => {
      /* Requests report a sanitized database error. */
    });
  }
  async read<T>(run: (c: PoolClient) => Promise<T>): Promise<T> {
    const c = await this.pool.connect();
    try {
      await c.query("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY");
      const result = await run(c);
      await c.query("COMMIT");
      return result;
    } catch (error) {
      await c.query("ROLLBACK").catch(() => {});
      throw error;
    } finally {
      c.release();
    }
  }
  async health() {
    const r = await this.pool.query(
      `SELECT id FROM ${this.schema}.paper_state WHERE id=1`,
    );
    if (!r.rowCount) throw new Error("Paper state missing");
    return { status: "ok", database: "available", mode: "paper-read-only" };
  }
  async latest(c: PoolClient): Promise<Valuation | null> {
    const { rows } = await c.query(
      `SELECT id::text, recorded_at, document->'summary' AS summary FROM ${this.schema}.paper_valuations v ORDER BY v.id DESC LIMIT 1`,
    );
    return rows[0]
      ? { ...rows[0], recorded_at: rows[0].recorded_at.toISOString() }
      : null;
  }
  async portfolio(): Promise<Portfolio> {
    return this.read(async (c) => {
      const { rows } =
        await c.query(`SELECT document->'settings'->>'initial' AS initial_usdc, document->>'cash' AS current_cash_usdc,
        (SELECT count(*)::int FROM ${this.schema}.paper_positions WHERE (document->>'quantity')::numeric>0) AS open_positions
        FROM ${this.schema}.paper_state WHERE id=1`);
      if (!rows[0]) throw new Error("Paper state missing");
      const valuation = await this.latest(c);
      const last = await c.query(
        `SELECT max(GREATEST((document->'source'->>'received_at')::bigint, (document->>'processed_at')::bigint)) AS at FROM ${this.schema}.paper_orders`,
      );
      const latest_operation_at = last.rows[0].at
        ? new Date(Number(last.rows[0].at) * 1000).toISOString()
        : null;
      return {
        ...rows[0],
        fetched_at: new Date().toISOString(),
        valuation,
        latest_operation_at,
        state_ahead_of_valuation:
          !!latest_operation_at &&
          (!valuation || latest_operation_at > valuation.recorded_at),
        stale:
          !valuation || Date.now() - Date.parse(valuation.recorded_at) > 180000,
      };
    });
  }
  async positions(f: Filters) {
    return this.page<Position>("paper_positions", f, false);
  }
  async operations(f: Filters) {
    const page = await this.page<Operation>("paper_orders", f, true);
    page.items = page.items.map((o) => ({
      ...o,
      reason: reasons[o.status] ?? `Motif moteur : ${o.status}`,
    }));
    return page;
  }
  private async page<T>(table: string, f: Filters, orders: boolean) {
    return this.read(async (c) => {
      const values: unknown[] = [];
      const clauses: string[] = [];
      const add = (sql: string, value: unknown) => {
        values.push(value);
        clauses.push(sql.replace("?", `$${values.length}`));
      };
      const path = orders ? "document->'source'" : "document";
      if (f.wallet) add(`${path}->>'wallet' = ?`, f.wallet);
      if (f.mint) add(`${path}->>'mint' ILIKE ?`, `%${f.mint}%`);
      if (orders) {
        if (f.status) add("document->>'status' = ?", f.status);
        if (f.side)
          add("(document->'source'->>'buy')::boolean = ?", f.side === "BUY");
        if (f.from)
          add(
            "(document->'source'->>'received_at')::bigint >= ?",
            Math.ceil(Date.parse(f.from) / 1000),
          );
        if (f.to)
          add(
            "(document->'source'->>'received_at')::bigint <= ?",
            Math.floor(Date.parse(f.to) / 1000),
          );
      } else if (f.state)
        clauses.push(
          `(document->>'quantity')::numeric ${f.state === "open" ? ">" : "="} 0`,
        );
      const where = clauses.length ? `WHERE ${clauses.join(" AND ")}` : "";
      const total = await c.query(
        `SELECT count(*)::int AS n FROM ${this.schema}.${table} ${where}`,
        values,
      );
      const sort = orders
        ? "(document->'source'->>'received_at')::bigint DESC, (document->>'sequence')::bigint DESC, event_key"
        : "position_key";
      const rows = await c.query(
        `SELECT document ${orders ? ", event_key" : ""} FROM ${this.schema}.${table} ${where} ORDER BY ${sort} LIMIT $${values.length + 1} OFFSET $${values.length + 2}`,
        [...values, f.limit, f.offset],
      );
      return {
        items: rows.rows.map((r) =>
          orders ? { ...r.document, event_key: r.event_key } : r.document,
        ) as T[],
        total: total.rows[0].n as number,
        limit: f.limit,
        offset: f.offset,
      };
    });
  }
  async valuations(f: Filters) {
    return this.read(async (c) => {
      const values: unknown[] = [];
      const clauses: string[] = [];
      for (const [date, op] of [
        [f.from, ">="],
        [f.to, "<="],
      ] as const)
        if (date) {
          values.push(date);
          clauses.push(`recorded_at ${op} $${values.length}::timestamptz`);
        }
      const where = clauses.length ? `WHERE ${clauses.join(" AND ")}` : "";
      const count = await c.query(
        `SELECT count(*)::int AS n FROM ${this.schema}.paper_valuations ${where}`,
        values,
      );
      const rows = await c.query(
        `SELECT id::text, recorded_at, document->'summary' AS summary FROM ${this.schema}.paper_valuations v ${where} ORDER BY v.id DESC LIMIT $${values.length + 1} OFFSET $${values.length + 2}`,
        [...values, f.limit, f.offset],
      );
      return {
        items: rows.rows.map((r) => ({
          ...r,
          recorded_at: r.recorded_at.toISOString(),
        })) as Valuation[],
        total: count.rows[0].n as number,
        limit: f.limit,
        offset: f.offset,
      };
    });
  }
  async wallets() {
    return this.read(async (c) => {
      const { rows } = await c.query(
        `SELECT wallet FROM ${this.schema}.paper_wallets ORDER BY wallet`,
      );
      const valuation = await this.latest(c);
      return {
        recorded_at: valuation?.recorded_at ?? null,
        items: rows.map((r) => ({
          wallet: r.wallet as string,
          summary: valuation?.summary.by_wallet[r.wallet] ?? null,
        })),
      };
    });
  }
  async monitoring() {
    return this.read(async (c) => {
      const { rows } = await c.query(
        `SELECT count(*)::int AS n, max((document->>'received_at')::bigint) AS at FROM ${this.schema}.paper_sources`,
      );
      const state = await c.query(
        `SELECT document->>'gap_count' AS gaps FROM ${this.schema}.paper_state WHERE id=1`,
      );
      return {
        fetched_at: new Date().toISOString(),
        grpc_connected: null,
        last_event_at: null,
        last_recognized_trade_at: rows[0].at
          ? new Date(Number(rows[0].at) * 1000).toISOString()
          : null,
        persisted_sources: rows[0].n,
        gap_count: Number(state.rows[0]?.gaps ?? 0),
        reconnects: null,
        counters: Object.fromEntries(
          [
            "EVENTS_RECEIVED",
            "OBSERVED_TRADE",
            "NOT_TARGET_OWNER",
            "NOT_A_SWAP",
            "UNSUPPORTED_PROGRAM",
            "UNSUPPORTED_INSTRUCTION",
            "DECODE_ERROR",
          ].map((k) => [k, null]),
        ),
        explanation:
          "Les compteurs Yellowstone existent uniquement dans les logs Rust. Les sources paper sont des swaps reconnus et persistés, pas tous les événements reçus. gap_count inclut démarrages, coupures et invalidations ; ce n’est pas un compteur de reconnexions. État gRPC inconnu.",
      };
    });
  }
}
