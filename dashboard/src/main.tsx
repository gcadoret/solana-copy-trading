import React, { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Chart } from "./Chart";
import type {
  Monitoring,
  Operation,
  Page,
  Portfolio,
  Position,
  Valuation,
  WalletSummary,
} from "../server/types";
import "./style.css";

type Tab = "Portefeuille" | "Positions" | "Transactions" | "Surveillance";
type Wallets = {
  recorded_at: string | null;
  items: { wallet: string; summary: WalletSummary | null }[];
};
interface Data {
  portfolio: Portfolio;
  valuations: Page<Valuation>;
  wallets: Wallets;
  monitoring: Monitoring;
  positions: Page<Position>;
  operations: Page<Operation>;
  allocation: Page<Position>;
}
const num = (v: string | number | null | undefined, digits = 6) =>
  v == null
    ? "—"
    : new Intl.NumberFormat("fr-FR", { maximumFractionDigits: digits }).format(
        Number(v),
      );
const money = (v: string | null | undefined) =>
  v == null ? "—" : `${num(v)} USDC`;
const time = (v: string | number | null | undefined) =>
  v == null
    ? "Indisponible"
    : new Intl.DateTimeFormat("fr-FR", {
        timeZone: "Europe/Paris",
        dateStyle: "short",
        timeStyle: "medium",
      }).format(typeof v === "number" ? v * 1000 : new Date(v));
const short = (s: string) => `${s.slice(0, 6)}…${s.slice(-5)}`;
const sign = (v?: string | null) =>
  v == null ? "" : Number(v) < 0 ? "negative" : Number(v) > 0 ? "positive" : "";
function Address({ value }: { value: string }) {
  return (
    <span className="address" title={value}>
      {short(value)}
    </span>
  );
}
function Kpi({
  label,
  value,
  note,
  tone = "",
}: {
  label: string;
  value: string;
  note: string;
  tone?: string;
}) {
  return (
    <article className="kpi">
      <span>{label}</span>
      <strong className={tone}>{value}</strong>
      <small>{note}</small>
    </article>
  );
}
function Pager({
  page,
  change,
}: {
  page: Page<unknown>;
  change: (n: number) => void;
}) {
  return (
    <div className="pager">
      <span>
        {page.total
          ? `${page.offset + 1}–${Math.min(page.offset + page.limit, page.total)} sur ${page.total}`
          : "0 résultat"}
      </span>
      <button
        disabled={page.offset === 0}
        onClick={() => change(Math.max(0, page.offset - page.limit))}
      >
        Précédent
      </button>
      <button
        disabled={page.offset + page.limit >= page.total}
        onClick={() => change(page.offset + page.limit)}
      >
        Suivant
      </button>
    </div>
  );
}
async function get<T>(url: string, signal: AbortSignal): Promise<T> {
  const r = await fetch(url, {
    signal: AbortSignal.any([signal, AbortSignal.timeout(12000)]),
    cache: "no-store",
    credentials: "same-origin",
  });
  if (!r.ok)
    throw new Error(
      r.status === 401
        ? "Authentification requise. Rechargez la page pour vous reconnecter."
        : `API indisponible (HTTP ${r.status}). Les dernières données sont conservées.`,
    );
  return r.json();
}
function App() {
  const [tab, setTab] = useState<Tab>("Portefeuille");
  const [data, setData] = useState<Data | null>(null);
  const [error, setError] = useState("");
  const [updated, setUpdated] = useState<string | null>(null);
  const [refresh, setRefresh] = useState(0);
  const [loading, setLoading] = useState(true);
  const [wallet, setWallet] = useState("");
  const [mint, setMint] = useState("");
  const [status, setStatus] = useState("");
  const [side, setSide] = useState("");
  const [positionState, setPositionState] = useState("open");
  const [opOffset, setOpOffset] = useState(0);
  const [posOffset, setPosOffset] = useState(0);
  useEffect(() => {
    const controller = new AbortController();
    let timer: ReturnType<typeof setTimeout>;
    let cancelled = false;
    setLoading(true);
    const load = async () => {
      try {
        const common = { wallet, mint };
        const op = new URLSearchParams({
          ...common,
          ...(status ? { status } : {}),
          ...(side ? { side } : {}),
          limit: "50",
          offset: String(opOffset),
        });
        const pos = new URLSearchParams({
          ...common,
          ...(positionState ? { state: positionState } : {}),
          limit: "50",
          offset: String(posOffset),
        });
        if (!wallet) {
          op.delete("wallet");
          pos.delete("wallet");
        }
        if (!mint) {
          op.delete("mint");
          pos.delete("mint");
        }
        const [
          portfolio,
          valuations,
          wallets,
          monitoring,
          positions,
          operations,
          allocation,
        ] = await Promise.all([
          get<Portfolio>("/api/portfolio", controller.signal),
          get<Page<Valuation>>("/api/valuations?limit=1000", controller.signal),
          get<Wallets>("/api/wallets", controller.signal),
          get<Monitoring>("/api/monitoring", controller.signal),
          get<Page<Position>>(`/api/positions?${pos}`, controller.signal),
          get<Page<Operation>>(`/api/operations?${op}`, controller.signal),
          get<Page<Position>>(
            "/api/positions?state=open&limit=200",
            controller.signal,
          ),
        ]);
        if (!cancelled) {
          setData({
            portfolio,
            valuations,
            wallets,
            monitoring,
            positions,
            operations,
            allocation,
          });
          setError("");
          setUpdated(new Date().toISOString());
        }
      } catch (e) {
        if (!cancelled)
          setError(e instanceof Error ? e.message : "Connexion API impossible");
      } finally {
        if (!cancelled) {
          setLoading(false);
          timer = setTimeout(load, 8000);
        }
      }
    };
    void load();
    return () => {
      cancelled = true;
      clearTimeout(timer);
      controller.abort();
    };
  }, [wallet, mint, status, side, positionState, opOffset, posOffset, refresh]);
  const p = data?.portfolio;
  const s = p?.valuation?.summary;
  const stale =
    !!error || !p || p.stale || Date.now() - Date.parse(updated ?? "") > 20000;
  const changeFilter = (set: (v: string) => void, v: string) => {
    set(v);
    setOpOffset(0);
    setPosOffset(0);
  };
  const go = (next: Tab) => {
    setTab(next);
    setWallet("");
    setMint("");
    setStatus("");
    setSide("");
    setOpOffset(0);
    setPosOffset(0);
  };
  const filters = (
    <div className="filters">
      <label>
        Wallet suivi
        <select
          value={wallet}
          onChange={(e) => changeFilter(setWallet, e.target.value)}
        >
          <option value="">Tous les wallets</option>
          {data?.wallets.items.map((w) => (
            <option key={w.wallet} value={w.wallet}>
              {short(w.wallet)}
            </option>
          ))}
        </select>
      </label>
      <label>
        Token / mint
        <input
          value={mint}
          onChange={(e) => changeFilter(setMint, e.target.value)}
          placeholder="Rechercher un mint…"
        />
      </label>
      {tab === "Transactions" ? (
        <>
          <label>
            Sens
            <select
              value={side}
              onChange={(e) => changeFilter(setSide, e.target.value)}
            >
              <option value="">BUY et SELL</option>
              <option>BUY</option>
              <option>SELL</option>
            </select>
          </label>
          <label>
            Statut
            <select
              value={status}
              onChange={(e) => changeFilter(setStatus, e.target.value)}
            >
              <option value="">Tous les statuts</option>
              {[
                "PENDING",
                "FILLED",
                "SKIPPED_UNPRICED",
                "SKIPPED_UNKNOWN_INVENTORY",
                "SKIPPED_INVALID_SOURCE",
                "SKIPPED_NOT_TARGET_OWNER",
                "SKIPPED_OUT_OF_ORDER",
                "SKIPPED_POSITION_LIMIT",
                "SKIPPED_INSUFFICIENT_BALANCE",
                "SKIPPED_DUST",
                "SKIPPED_NO_POSITION",
              ].map((v) => (
                <option key={v}>{v}</option>
              ))}
            </select>
          </label>
        </>
      ) : (
        <label>
          Positions
          <select
            value={positionState}
            onChange={(e) => changeFilter(setPositionState, e.target.value)}
          >
            <option value="open">Ouvertes</option>
            <option value="closed">Clôturées</option>
            <option value="">Toutes</option>
          </select>
        </label>
      )}
    </div>
  );
  return (
    <div className="shell">
      <aside>
        <a
          className="brand"
          href="#"
          onClick={(e) => {
            e.preventDefault();
            go("Portefeuille");
          }}
        >
          <span className="logo">≋</span>
          <span>
            SOLANA<small>Paper Observatory</small>
          </span>
        </a>
        <div className="nav-label">ESPACE D’OBSERVATION</div>
        <nav aria-label="Navigation principale">
          {(
            [
              "Portefeuille",
              "Positions",
              "Transactions",
              "Surveillance",
            ] as Tab[]
          ).map((v, i) => (
            <button
              key={v}
              className={tab === v ? "active" : ""}
              aria-current={tab === v ? "page" : undefined}
              onClick={() => go(v)}
            >
              <span aria-hidden="true">{["◫", "▤", "⇄", "◎"][i]}</span>
              {v}
            </button>
          ))}
        </nav>
        <div className="aside-foot">
          <span className="dot" /> PostgreSQL · lecture seule
          <small>
            Aucune exécution de trade
            <br />
            Aucun portefeuille réel connecté
          </small>
        </div>
      </aside>
      <main>
        <div className="paper-banner">
          <span>◈</span> PAPER TRADING — AUCUN ARGENT RÉEL{" "}
          <span className="banner-end">SIMULATION UNIQUEMENT</span>
        </div>
        <header>
          <div>
            <p className="eyebrow">MONITORING / {tab.toUpperCase()}</p>
            <h1>{tab}</h1>
            <p className="subtitle">
              {tab === "Portefeuille"
                ? "Votre portefeuille virtuel, en toute transparence."
                : tab === "Surveillance"
                  ? "Ce que les données persistées permettent réellement de savoir."
                  : "Consultation des données de simulation du moteur Rust."}
            </p>
          </div>
          <button className="refresh" onClick={() => setRefresh((x) => x + 1)}>
            ↻ Actualiser
          </button>
        </header>
        <div className="freshness">
          <span className={`dot ${stale ? "amber" : ""}`} />
          <strong>
            {stale ? "Données à vérifier" : "Lecture API réussie"}
          </strong>
          <span>Dernière actualisation : {time(updated)}</span>
          <span>Polling 8 s · Europe/Paris</span>
        </div>
        {error && (
          <div className="notice danger" role="alert">
            {error}
          </div>
        )}
        {data && loading && (
          <p className="chart-note" role="status">
            Actualisation des filtres et données…
          </p>
        )}
        {!data && !error && (
          <div className="empty" role="status">
            Lecture du portefeuille PostgreSQL…
          </div>
        )}
        {data && (
          <>
            {tab === "Portefeuille" && (
              <>
                <div className="section-heading">
                  <h2>Vue d’ensemble</h2>
                  <span className="badge">FONDS VIRTUELS · USDC</span>
                </div>
                <div className="kpis">
                  <Kpi
                    label="Capital initial"
                    value={money(p!.initial_usdc)}
                    note="Paramètres persistés du moteur"
                  />
                  <Kpi
                    label="Solde disponible actuel"
                    value={money(p!.current_cash_usdc)}
                    note="État comptable lu maintenant"
                  />
                  <Kpi
                    label="Positions cotables"
                    value={money(s?.priced_positions_usdc)}
                    note="Valeur estimée au dernier mark"
                  />
                  <Kpi
                    label="Capital total valorisable"
                    value={money(s?.priced_capital_usdc)}
                    note="Cash + positions cotables au mark"
                  />
                  <Kpi
                    label="P&L réalisé"
                    value={money(s?.realized_usdc)}
                    note="Au dernier mark · frais comptabilisés"
                    tone={sign(s?.realized_usdc)}
                  />
                  <Kpi
                    label="P&L latent cotable"
                    value={money(s?.unrealized_priced_usdc)}
                    note="Partie cotable uniquement · indicatif"
                    tone={sign(s?.unrealized_priced_usdc)}
                  />
                  <Kpi
                    label="P&L net après frais"
                    value={money(s?.reliable ? s.net_pnl_usdc : null)}
                    note={
                      s?.reliable
                        ? "Au dernier mark · hors frais de liquidation"
                        : "Indisponible si valorisation incomplète"
                    }
                    tone={sign(s?.reliable ? s.net_pnl_usdc : null)}
                  />
                  <Kpi
                    label="Positions ouvertes actuelles"
                    value={num(p!.open_positions, 0)}
                    note={`${s ? num(s.unpriced_positions, 0) : "—"} sans valorisation au mark · ${s ? `${s.buys} BUY / ${s.sells} SELL` : "— opérations"} au mark`}
                  />
                </div>
                <div
                  className={`notice ${p!.stale || !s?.reliable ? "warning" : ""}`}
                >
                  <strong>
                    Dernière valorisation : {time(p!.valuation?.recorded_at)}
                  </strong>
                  <span>
                    {!s
                      ? "Aucun mark persisté : les P&L et les graphiques restent indisponibles."
                      : p!.stale
                        ? "Valorisation obsolète : ces montants ne représentent pas des cours actuels."
                        : !s.reliable
                          ? "Valorisation partielle : P&L net et drawdown indisponibles."
                          : "Valorisation indicative du moteur, à l’horodatage affiché."}
                    {p!.state_ahead_of_valuation
                      ? " Des opérations plus récentes existent ; elles ne figurent pas encore dans ce mark."
                      : ""}
                  </span>
                </div>
                {data.operations.total === 0 && (
                  <div className="notice">
                    Aucune opération virtuelle pour le moment. Le moteur paper
                    peut être initialisé sans avoir encore reçu ou simulé de
                    trade.
                  </div>
                )}
                <div className="charts">
                  <section className="panel">
                    <h2>Évolution du capital</h2>
                    <p>Marks complets persistés · USDC</p>
                    <Chart rows={data.valuations.items} kind="capital" />
                  </section>
                  <section className="panel">
                    <h2>Gains et pertes</h2>
                    <p>Réalisé et latent cotable · USDC</p>
                    <Chart rows={data.valuations.items} kind="pnl" />
                  </section>
                </div>
                <p className="chart-note">
                  {data.valuations.items.length} derniers marks sur{" "}
                  {data.valuations.total}. Chaque point correspond à une
                  valorisation enregistrée ; aucun point interpolé. Les marks
                  incomplets sont absents du capital et du drawdown. Les
                  timestamps identiques affichent le dernier mark.
                </p>
                <div className="charts">
                  <section className="panel">
                    <h2>Drawdown maximal observé</h2>
                    <p>Valeur persistée par le moteur · historique discret</p>
                    <Chart rows={data.valuations.items} kind="drawdown" />
                  </section>
                  <section className="panel">
                    <h2>Répartition des positions ouvertes</h2>
                    <p>Coût de revient restant · USDC, frais d’achat inclus</p>
                    {data.allocation.items.length ? (
                      <>
                        <div className="allocation">
                          {data.allocation.items.slice(0, 12).map((r) => (
                            <div key={`${r.wallet}:${r.mint}`}>
                              <span title={`${r.wallet} / ${r.mint}`}>
                                {short(r.mint)} <small>{short(r.wallet)}</small>
                              </span>
                              <meter
                                min={0}
                                max={Math.max(
                                  ...data.allocation.items.map((v) =>
                                    Number(v.cost),
                                  ),
                                  1,
                                )}
                                value={Number(r.cost)}
                              />
                              <b>{money(r.cost)}</b>
                            </div>
                          ))}
                        </div>
                        <small>
                          Affichage de{" "}
                          {Math.min(12, data.allocation.items.length)} positions
                          sur {data.allocation.total}. Répartition par coût,
                          valeurs de marché individuelles non persistées.
                        </small>
                      </>
                    ) : (
                      <div className="empty">Aucune position ouverte.</div>
                    )}
                  </section>
                </div>
                <section className="panel">
                  <h2>Performance par wallet suivi</h2>
                  <p>
                    Dernière valorisation : {time(data.wallets.recorded_at)} ·
                    latent limité aux positions cotables
                  </p>
                  <div className="table-wrap">
                    <table>
                      <thead>
                        <tr>
                          <th>Wallet</th>
                          <th>Réalisé USDC</th>
                          <th>Latent cotable USDC</th>
                          <th>Positions cotables USDC</th>
                          <th>Non valorisables</th>
                          <th>BUY / SELL</th>
                        </tr>
                      </thead>
                      <tbody>
                        {data.wallets.items.map((w) => (
                          <tr key={w.wallet}>
                            <td>
                              <Address value={w.wallet} />
                            </td>
                            <td className={sign(w.summary?.realized_usdc)}>
                              {num(w.summary?.realized_usdc)}
                            </td>
                            <td
                              className={sign(
                                w.summary?.unrealized_priced_usdc,
                              )}
                            >
                              {num(w.summary?.unrealized_priced_usdc)}
                            </td>
                            <td>{num(w.summary?.priced_positions_usdc)}</td>
                            <td>{num(w.summary?.unpriced_positions)}</td>
                            <td>
                              {w.summary
                                ? `${w.summary.buys} / ${w.summary.sells}`
                                : "—"}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                  {!data.wallets.items.length && (
                    <div className="empty">
                      Aucun wallet enregistré par le moteur.
                    </div>
                  )}
                  <small>
                    « — » : aucune performance persistée pour ce wallet.
                  </small>
                </section>
              </>
            )}
            {tab === "Positions" && (
              <section className="panel">
                <h2>Positions virtuelles</h2>
                <p>
                  Une position par wallet et mint. Les prix de marché et P&L
                  latents individuels ne sont pas persistés ; ils restent
                  indisponibles.
                </p>
                {filters}
                <div className="table-wrap">
                  <table>
                    <thead>
                      <tr>
                        <th>Wallet</th>
                        <th>Token / mint</th>
                        <th>État</th>
                        <th>Quantité</th>
                        <th>Coût restant USDC</th>
                        <th>P&L réalisé USDC</th>
                        <th>P&L latent</th>
                        <th>BUY / SELL</th>
                      </tr>
                    </thead>
                    <tbody>
                      {data.positions.items.map((r) => (
                        <tr key={`${r.wallet}:${r.mint}`}>
                          <td>
                            <Address value={r.wallet} />
                          </td>
                          <td>
                            <Address value={r.mint} />
                          </td>
                          <td>
                            <span className="badge">
                              {Number(r.quantity) > 0 ? "OUVERTE" : "CLÔTURÉE"}
                            </span>
                          </td>
                          <td title={r.quantity}>{num(r.quantity, 18)}</td>
                          <td>{num(r.cost)}</td>
                          <td className={sign(r.realized)}>
                            {num(r.realized)}
                          </td>
                          <td>Indisponible</td>
                          <td>
                            {r.buys} / {r.sells}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
                {!data.positions.items.length && (
                  <div className="empty">
                    Aucune position correspondant aux filtres.
                  </div>
                )}
                <Pager page={data.positions} change={setPosOffset} />
              </section>
            )}
            {tab === "Transactions" && (
              <section className="panel">
                <h2>Opérations virtuelles du moteur</h2>
                <p>
                  Le lien Solscan ouvre la transaction réelle observée du
                  trader, qui est la source de l’opération fictive.
                </p>
                {filters}
                <div className="table-wrap">
                  <table>
                    <thead>
                      <tr>
                        <th>Réception · Paris</th>
                        <th>Wallet / mint</th>
                        <th>Sens</th>
                        <th>Montant virtuel USDC</th>
                        <th>Quantité virtuelle</th>
                        <th>Prix USDC</th>
                        <th>Frais USDC</th>
                        <th>Statut / motif</th>
                        <th>Source réelle</th>
                      </tr>
                    </thead>
                    <tbody>
                      {data.operations.items.map((r) => (
                        <tr key={r.event_key}>
                          <td>
                            {time(r.source.received_at)}
                            <small>Traitement : {time(r.processed_at)}</small>
                          </td>
                          <td>
                            <Address value={r.source.wallet} />
                            <small>
                              <Address value={r.source.mint} />
                            </small>
                          </td>
                          <td>
                            <span
                              className={`badge ${r.source.buy ? "buy" : "sell"}`}
                            >
                              {r.source.buy ? "BUY" : "SELL"}
                            </span>
                          </td>
                          <td>
                            {r.status === "FILLED" ? num(r.notional_usdc) : "—"}
                          </td>
                          <td title={r.filled_quantity}>
                            {r.status === "FILLED"
                              ? num(r.filled_quantity, 18)
                              : "—"}
                          </td>
                          <td>{num(r.execution_price_usdc, 12)}</td>
                          <td>
                            {r.status === "FILLED" ? num(r.fees_usdc) : "—"}
                          </td>
                          <td>
                            <span
                              className={`status ${r.status === "FILLED" ? "positive" : ""}`}
                            >
                              {r.status}
                            </span>
                            <small>{r.reason}</small>
                          </td>
                          <td>
                            <a
                              href={`https://solscan.io/tx/${encodeURIComponent(r.source.signature)}`}
                              target="_blank"
                              rel="noreferrer"
                            >
                              {short(r.source.signature)} ↗
                            </a>
                            <small>Instruction {r.source.instruction}</small>
                            <details>
                              <summary>Données observées</summary>
                              <p>
                                Quantité : {num(r.source.quantity, 18)}
                                <br />
                                Quote : {num(r.source.quote_amount, 18)}
                                <br />
                                Mint quote :{" "}
                                <span className="break">
                                  {r.source.quote_mint}
                                </span>
                                <br />
                                Montant conservé dans sa devise d’origine, sans
                                conversion.
                              </p>
                            </details>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
                {!data.operations.items.length && (
                  <div className="empty">
                    Aucune opération virtuelle correspondant aux filtres. Aucune
                    transaction fictive n’est créée par ce dashboard.
                  </div>
                )}
                <Pager page={data.operations} change={setOpOffset} />
              </section>
            )}
            {tab === "Surveillance" && (
              <>
                <div className="section-heading">
                  <h2>Yellowstone / couverture</h2>
                  <span className="badge neutral">ÉTAT GRPC INCONNU</span>
                </div>
                <div className="kpis">
                  <Kpi
                    label="Dernier événement reçu"
                    value="Indisponible"
                    note="Horodatage non persisté"
                  />
                  <Kpi
                    label="Dernier swap paper persisté"
                    value={time(data.monitoring.last_recognized_trade_at)}
                    note="Réception locale · source reconnue uniquement"
                  />
                  <Kpi
                    label="Sources paper persistées"
                    value={num(data.monitoring.persisted_sources, 0)}
                    note="Distinctes de tous les événements Yellowstone"
                  />
                  <Kpi
                    label="Gaps de couverture"
                    value={num(data.monitoring.gap_count, 0)}
                    note="Démarrages, coupures et invalidations"
                  />
                </div>
                <div className="notice warning">
                  {data.monitoring.explanation}
                </div>
                <section className="panel">
                  <h2>Compteurs du décodeur</h2>
                  <p>
                    Absence de télémétrie persistée : aucune valeur n’est
                    déduite du statut Docker.
                  </p>
                  <div className="table-wrap">
                    <table>
                      <thead>
                        <tr>
                          <th>Signal</th>
                          <th>Valeur</th>
                          <th>Disponibilité</th>
                        </tr>
                      </thead>
                      <tbody>
                        {Object.keys(data.monitoring.counters).map((k) => (
                          <tr key={k}>
                            <td className="address">{k}</td>
                            <td>—</td>
                            <td>Logs Rust uniquement</td>
                          </tr>
                        ))}
                        <tr>
                          <td>RECONNEXIONS</td>
                          <td>—</td>
                          <td>Non persistées séparément</td>
                        </tr>
                      </tbody>
                    </table>
                  </div>
                </section>
                <section className="panel">
                  <h2>Persistance minimale proposée</h2>
                  <p>
                    Ajouter ultérieurement une table de télémétrie écrite par
                    Rust : instance, horodatage, dernier événement, dernier
                    trade reconnu, état de connexion déclaré, compteurs cumulés
                    par code et reconnexions. Enregistrer séparément les
                    transitions de couverture. Cette évolution est documentée et
                    n’est pas appliquée au moteur existant.
                  </p>
                </section>
              </>
            )}
          </>
        )}
        <footer>
          Paper Observatory{" "}
          <span>
            Lecture seule · Prix indicatifs · Aucune clé privée · Aucun ordre
            réel
          </span>
        </footer>
      </main>
    </div>
  );
}
createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
