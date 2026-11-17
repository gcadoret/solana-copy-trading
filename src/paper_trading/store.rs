use super::engine::{Settings, State};
use anyhow::Result;
use diesel::{
    connection::SimpleConnection,
    prelude::*,
    r2d2::{ConnectionManager, Pool},
    sql_types::Text,
};

#[derive(Clone)]
pub struct Store(pub Pool<ConnectionManager<PgConnection>>);
#[derive(QueryableByName)]
struct Document {
    #[diesel(sql_type = Text)]
    document: String,
}
impl Store {
    pub fn connect(url: &str, settings: &Settings) -> Result<Self> {
        let pool = Pool::builder()
            .max_size(3)
            .build(ConnectionManager::new(url))?;
        let store = Self(pool);
        let mut conn = store.0.get()?;
        conn.batch_execute(include_str!(
            "../../migrations/2026-11-16-120000_paper_trading/up.sql"
        ))?;
        let initial = serde_json::to_string(&State::new(settings.clone())?)?;
        diesel::sql_query(
            "INSERT INTO paper_state(id,document) VALUES(1,$1::jsonb) ON CONFLICT DO NOTHING",
        )
        .bind::<Text, _>(initial)
        .execute(&mut conn)?;
        // The persisted settings govern restarts; never reset money from env.
        store.transact(|_| Ok(()))?;
        Ok(store)
    }
    pub fn read(&self) -> Result<State> {
        let row: Document = diesel::sql_query("SELECT document::text FROM paper_state WHERE id=1")
            .get_result(&mut self.0.get()?)?;
        Ok(serde_json::from_str(&row.document)?)
    }
    pub fn transact<T>(&self, apply: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
        let mut conn = self.0.get()?;
        conn.transaction::<_, anyhow::Error, _>(|conn| {
            let row: Document = diesel::sql_query("SELECT document::text FROM paper_state WHERE id=1 FOR UPDATE").get_result(conn)?;
            let mut state: State = serde_json::from_str(&row.document)?;
            let result = apply(&mut state)?;
            diesel::sql_query("UPDATE paper_state SET document=$1::jsonb WHERE id=1")
                .bind::<Text,_>(serde_json::to_string(&state)?).execute(conn)?;
            diesel::sql_query("INSERT INTO paper_settings VALUES(1,$1::jsonb) ON CONFLICT(id) DO NOTHING")
                .bind::<Text,_>(serde_json::to_string(&state.settings)?).execute(conn)?;
            for (key, order) in &state.orders {
                diesel::sql_query("INSERT INTO paper_wallets VALUES($1) ON CONFLICT DO NOTHING").bind::<Text,_>(&order.source.wallet).execute(conn)?;
                diesel::sql_query("INSERT INTO paper_sources VALUES($1,$2::jsonb) ON CONFLICT DO NOTHING")
                    .bind::<Text,_>(key).bind::<Text,_>(serde_json::to_string(&order.source)?).execute(conn)?;
                diesel::sql_query("INSERT INTO paper_orders VALUES($1,$2::jsonb) ON CONFLICT(event_key) DO UPDATE SET document=EXCLUDED.document")
                    .bind::<Text,_>(key).bind::<Text,_>(serde_json::to_string(order)?).execute(conn)?;
            }
            for (key, position) in &state.positions {
                diesel::sql_query("INSERT INTO paper_positions VALUES($1,$2::jsonb) ON CONFLICT(position_key) DO UPDATE SET document=EXCLUDED.document")
                    .bind::<Text,_>(key).bind::<Text,_>(serde_json::to_string(position)?).execute(conn)?;
            }
            for movement in &state.movements {
                diesel::sql_query("INSERT INTO paper_movements VALUES($1,$2::jsonb) ON CONFLICT DO NOTHING")
                    .bind::<Text,_>(&movement.key).bind::<Text,_>(serde_json::to_string(movement)?).execute(conn)?;
            }
            Ok(result)
        })
    }
    pub fn valuation(&self, value: &impl serde::Serialize) -> Result<()> {
        diesel::sql_query("INSERT INTO paper_valuations(document) VALUES($1::jsonb)")
            .bind::<Text, _>(serde_json::to_string(value)?)
            .execute(&mut self.0.get()?)?;
        Ok(())
    }
    pub fn register_wallets(&self, wallets: &[String]) -> Result<()> {
        for wallet in wallets {
            diesel::sql_query("INSERT INTO paper_wallets VALUES($1) ON CONFLICT DO NOTHING")
                .bind::<Text, _>(wallet)
                .execute(&mut self.0.get()?)?;
        }
        Ok(())
    }
    pub fn latest_valuation(&self) -> Result<Option<serde_json::Value>> {
        let row = diesel::sql_query("SELECT json_build_object('recorded_at',recorded_at,'valuation',document)::text AS document FROM paper_valuations ORDER BY id DESC LIMIT 1")
            .get_result::<Document>(&mut self.0.get()?).optional()?;
        Ok(row.map(|r| serde_json::from_str(&r.document)).transpose()?)
    }
    pub fn baseline(&self, value: &serde_json::Value) -> Result<()> {
        diesel::sql_query("INSERT INTO paper_inventory_baselines(document) VALUES($1::jsonb)")
            .bind::<Text, _>(value.to_string())
            .execute(&mut self.0.get()?)?;
        Ok(())
    }
}
