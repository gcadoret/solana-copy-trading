"""Offline inspection of this audit's public RPC captures; no production decoder."""
import base64
from collections import Counter
from datetime import datetime, timezone
import json
from pathlib import Path

root = Path(__file__).resolve().parent
repo = root.parents[1]
snapshot = json.loads((repo / 'src/modules/decoder/pump_fun/instruction_layouts.json').read_text())
layouts = {(x['program'], bytes(x['discriminator'])): x for x in snapshot['instructions']}
pump = '6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P'
supported = {'buy', 'sell', 'sell_v2', 'buy_v3', 'sell_v3', 'buy_exact_quote_in_v3'}
alphabet = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz'

def decode(value):
    number = 0
    for char in value:
        number = number * 58 + alphabet.index(char)
    return bytes(len(value) - len(value.lstrip('1'))) + number.to_bytes((number.bit_length()+7)//8, 'big')

def inspect(result, wallet):
    message, meta = result['transaction']['message'], result['meta']
    keys = message['accountKeys'] + meta.get('loadedAddresses', {}).get('writable', []) + meta.get('loadedAddresses', {}).get('readonly', [])
    invocations = message['instructions'] + [ix for group in meta.get('innerInstructions', []) for ix in group['instructions']]
    trades = []
    for ix in invocations:
        program = keys[ix['programIdIndex']]
        definition = layouts.get((program, decode(ix['data'])[:8]))
        if not definition or not definition['is_swap'] or definition['user_index'] is None:
            continue
        user = keys[ix['accounts'][definition['user_index']]]
        if user != wallet:
            continue
        name = definition['name']
        side = 'BUY' if name.startswith('buy') else 'SELL' if name.startswith('sell') else 'ROUTE'
        event_verified = False
        if program == pump and name in supported:
            mint = keys[ix['accounts'][2 if name in ('buy', 'sell') else 1]]
            for log in meta.get('logMessages', []):
                if not log.startswith('Program data: '):
                    continue
                payload = base64.b64decode(log[14:])
                if payload[:8].hex() != 'bddb7fd34ee661ee':
                    continue
                event = payload[8:]
                if len(event) >= 217 and event[:32] == decode(mint) and event[49:81] == decode(wallet) and event[48] == (side == 'BUY'):
                    event_verified = True
        trades.append({'program': program, 'instruction': name, 'side': side,
                       'compatible_layout': program == pump and name in supported,
                       'event_identity_found_in_program_data': event_verified})
    return {'signature': result['transaction']['signatures'][0], 'slot': result['slot'],
            'time_utc': datetime.fromtimestamp(result['blockTime'], timezone.utc).isoformat(),
            'succeeded': meta['err'] is None, 'filter_passes': pump in keys,
            'target_is_signer': wallet in keys[:message['header']['numRequiredSignatures']],
            'trades': trades}

summaries = []
for path in root.glob('*.json'):
    data = json.loads(path.read_text(encoding='utf-8-sig'))
    if not isinstance(data, dict) or not isinstance(data.get('result'), list):
        continue
    entries = data['result']
    selected = entries if path.stem.startswith(('6DQAG', 'gVDX')) else [e for e in entries if e['err'] is None][:12]
    audited = []
    missing = []
    for entry in selected:
        if entry['err'] is not None:
            continue
        capture = root / 'transactions' / (entry['signature'] + '.json')
        if not capture.exists():
            missing.append(entry['signature'])
            continue
        audited.append(inspect(json.loads(capture.read_text(encoding='utf-8-sig'))['result'], path.stem))
    own = [trade for tx in audited if tx['succeeded'] for trade in tx['trades']]
    summaries.append({'wallet': path.stem, 'latest100_start_utc': datetime.fromtimestamp(entries[-1]['blockTime'], timezone.utc).isoformat(),
                      'latest100_end_utc': datetime.fromtimestamp(entries[0]['blockTime'], timezone.utc).isoformat(),
                      'signatures': len(entries), 'failed': sum(e['err'] is not None for e in entries),
                      'audited_successful': len(audited), 'missing_successful_captures': missing,
                      'own_swap_instructions': dict(Counter(t['side'] for t in own)),
                      'own_program_variants': dict(Counter(t['program'] + ':' + t['instruction'] for t in own)),
                      'own_swaps_excluded_by_filter': sum(len(tx['trades']) for tx in audited if not tx['filter_passes']),
                      'transactions': audited})
(root / 'summary.json').write_text(json.dumps({'wallets': summaries}, indent=2)+'\n', encoding='utf-8')
for summary in summaries:
    print(json.dumps({k:v for k,v in summary.items() if k != 'transactions' and k != 'missing_successful_captures'}), 'missing', len(summary['missing_successful_captures']))
