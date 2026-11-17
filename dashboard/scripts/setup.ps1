param(
    [string]$Schema = 'paper_v2',
    [string]$Role = 'dashboard_reader'
)
$ErrorActionPreference = 'Stop'
if ($Schema -cnotmatch '^[a-z_][a-z0-9_]*$' -or $Role -cnotmatch '^[a-z_][a-z0-9_]*$') { throw 'Invalid SQL identifier' }
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$envPath = Join-Path $root 'dashboard/.env'
if (Test-Path -LiteralPath $envPath) { throw "Configuration exists at $envPath. Reuse it; setup never rotates existing credentials." }
function Random-Hex {
    $bytes = New-Object byte[] 32
    $rng = [Security.Cryptography.RandomNumberGenerator]::Create()
    try { $rng.GetBytes($bytes) } finally { $rng.Dispose() }
    return ([BitConverter]::ToString($bytes)).Replace('-', '').ToLowerInvariant()
}
$dbPassword = Random-Hex
$webPassword = Random-Hex
Push-Location $root
try {
    # Only the DB container reads its own existing administrator credentials.
    $sql = @"
BEGIN;
CREATE ROLE "$Role" LOGIN PASSWORD '$dbPassword' NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION NOBYPASSRLS;
ALTER ROLE "$Role" SET default_transaction_read_only = on;
ALTER ROLE "$Role" SET statement_timeout = '5s';
GRANT USAGE ON SCHEMA "$Schema" TO "$Role";
GRANT SELECT ON "$Schema".paper_state, "$Schema".paper_positions, "$Schema".paper_orders, "$Schema".paper_sources, "$Schema".paper_valuations, "$Schema".paper_wallets TO "$Role";
COMMIT;
"@
    $sql | docker compose exec -T db sh -c 'psql -q -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"'
    if ($LASTEXITCODE -ne 0) { throw 'Read-only role creation failed; configuration was not written.' }
    $dbName = (docker compose exec -T db sh -c 'printf "%s" "$POSTGRES_DB"').Trim()
    if ($LASTEXITCODE -ne 0 -or !$dbName) { throw 'Cannot resolve database name' }
    $content = @"
DASHBOARD_DATABASE_URL=postgresql://${Role}:${dbPassword}@db:5432/$([uri]::EscapeDataString($dbName))
DASHBOARD_DB_SCHEMA=$Schema
DASHBOARD_USER=observateur
DASHBOARD_PASSWORD=$webPassword
"@
    [IO.File]::WriteAllText($envPath, $content + "`n", (New-Object Text.UTF8Encoding $false))
    Write-Host "Configuration saved to $envPath (ignored by Git)."
    Write-Host 'Browser login: observateur. Read DASHBOARD_PASSWORD locally in this file.'
    Write-Host 'No existing application or database service was restarted.'
} finally { Pop-Location }
