import { test } from "node:test";
import assert from "node:assert/strict";
import { Repository } from "../server/repository.js";
import { buildApp } from "../server/app.js";
const url = process.env.DASHBOARD_TEST_DATABASE_URL;
test(
  "real PostgreSQL: persisted values, filters, history, read-only role and endpoints",
  { skip: !url },
  async () => {
    const repo = new Repository(
      url!,
      process.env.DASHBOARD_DB_SCHEMA ?? "paper_v2",
    );
    const app = buildApp(repo, { user: "test", password: "0123456789abcdef" });
    const schema = repo.schema;
    try {
      const direct = await repo.pool.query(
        `SELECT document->>'cash' AS cash, document->'settings'->>'initial' AS initial FROM ${schema}.paper_state WHERE id=1`,
      );
      const portfolio = await repo.portfolio();
      assert.equal(portfolio.current_cash_usdc, direct.rows[0].cash);
      assert.equal(portfolio.initial_usdc, direct.rows[0].initial);
      const history = await repo.valuations({ limit: 10, offset: 0 });
      for (let i = 1; i < history.items.length; i++)
        assert.ok(BigInt(history.items[i-1].id) > BigInt(history.items[i].id), 'History must use numeric ID order');
      await repo.read(async c => {
        const expected = await c.query(`SELECT max(id)::text AS id FROM ${schema}.paper_valuations`);
        assert.equal((await repo.latest(c))?.id ?? null, expected.rows[0].id, 'Latest mark must use numeric ID order (244 > 99)');
      });
      if (history.items.length) {
        const persisted = await repo.pool.query(
          `SELECT document->'summary' AS summary FROM ${schema}.paper_valuations WHERE id=$1`,
          [history.items[0].id],
        );
        assert.deepEqual(history.items[0].summary, persisted.rows[0].summary);
      }
      const operations = await repo.operations({
        limit: 5,
        offset: 0,
        wallet: "x' OR true --",
      });
      assert.equal(operations.total, 0);
      assert.ok(
        (
          await repo.operations({
            limit: 5,
            offset: 0,
            from: "2026-01-01T00:00:00.123Z",
            to: "2026-12-31T23:59:59.999Z",
          })
        ).total >= 0,
      );
      const positions = await repo.positions({
        limit: 5,
        offset: 0,
        state: "closed",
      });
      assert.ok(positions.items.every((p) => Number(p.quantity) === 0));
      const monitoring = await repo.monitoring();
      assert.equal(monitoring.grpc_connected, null);
      assert.ok(Object.values(monitoring.counters).every((v) => v === null));
      // This tests privileges separately from the session's read-only default, without attempting writes.
      const privileges = await repo.pool.query(
        `SELECT has_table_privilege(current_user, $1, 'INSERT') AS ins, has_table_privilege(current_user, $1, 'UPDATE') AS upd, has_table_privilege(current_user, $1, 'DELETE') AS del, has_schema_privilege(current_user, $2, 'CREATE') AS cre`,
        [
          `${schema}.paper_orders`,
          process.env.DASHBOARD_DB_SCHEMA ?? "paper_v2",
        ],
      );
      assert.deepEqual(privileges.rows[0], {
        ins: false,
        upd: false,
        del: false,
        cre: false,
      });
      const headers = {
        authorization: `Basic ${Buffer.from("test:0123456789abcdef").toString("base64")}`,
      };
      for (const path of [
        "health",
        "portfolio",
        "positions",
        "operations",
        "valuations",
        "wallets",
        "monitoring",
      ])
        assert.equal(
          (await app.inject({ url: `/api/${path}`, headers })).statusCode,
          200,
        );
      assert.equal(
        (await repo.pool.query("SHOW default_transaction_read_only")).rows[0]
          .default_transaction_read_only,
        "on",
      );
    } finally {
      await app.close();
      await repo.pool.end();
    }
  },
);
