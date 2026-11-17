export interface Summary {
  cash_usdc: string;
  priced_positions_usdc: string;
  unpriced_positions: number;
  priced_capital_usdc: string;
  reliable: boolean;
  realized_usdc: string;
  unrealized_priced_usdc: string;
  net_pnl_usdc: string | null;
  buys: number;
  sells: number;
  max_drawdown: string | null;
  gap_count: number;
  by_wallet: Record<string, WalletSummary>;
  ignored: Record<string, number>;
}
export interface WalletSummary {
  realized_usdc: string;
  priced_positions_usdc: string;
  unrealized_priced_usdc: string;
  unpriced_positions: number;
  buys: number;
  sells: number;
}
export interface Valuation {
  id: string;
  recorded_at: string;
  summary: Summary;
}
export interface Position {
  wallet: string;
  mint: string;
  quantity: string;
  cost: string;
  realized: string;
  buys: number;
  sells: number;
}
export interface Operation {
  event_key: string;
  status: string;
  reason: string;
  due_at: number;
  processed_at: number | null;
  filled_quantity: string;
  notional_usdc: string;
  fees_usdc: string;
  execution_price_usdc: string | null;
  realized_usdc: string;
  source: {
    wallet: string;
    mint: string;
    signature: string;
    instruction: string;
    received_at: number;
    buy: boolean;
    quantity: string;
    quote_amount: string;
    quote_mint: string;
  };
}
export interface Portfolio {
  fetched_at: string;
  initial_usdc: string;
  current_cash_usdc: string;
  open_positions: number;
  valuation: Valuation | null;
  latest_operation_at: string | null;
  state_ahead_of_valuation: boolean;
  stale: boolean;
}
export interface Page<T> {
  items: T[];
  total: number;
  limit: number;
  offset: number;
}
export interface Monitoring {
  fetched_at: string;
  grpc_connected: null;
  last_event_at: null;
  last_recognized_trade_at: string | null;
  persisted_sources: number;
  gap_count: number;
  reconnects: null;
  counters: Record<string, null>;
  explanation: string;
}
