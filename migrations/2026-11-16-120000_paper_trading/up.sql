CREATE TABLE IF NOT EXISTS paper_state (
    id integer PRIMARY KEY CHECK (id = 1), document jsonb NOT NULL
);
CREATE TABLE IF NOT EXISTS paper_settings (id integer PRIMARY KEY, document jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS paper_wallets (wallet text PRIMARY KEY);
CREATE TABLE IF NOT EXISTS paper_sources (event_key text PRIMARY KEY, document jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS paper_orders (event_key text PRIMARY KEY REFERENCES paper_sources(event_key), document jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS paper_positions (position_key text PRIMARY KEY, document jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS paper_movements (event_key text PRIMARY KEY REFERENCES paper_sources(event_key), document jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS paper_valuations (id bigserial PRIMARY KEY, recorded_at timestamptz NOT NULL DEFAULT now(), document jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS paper_inventory_baselines (id bigserial PRIMARY KEY, recorded_at timestamptz NOT NULL DEFAULT now(), document jsonb NOT NULL);
