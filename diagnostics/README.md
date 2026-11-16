# Diagnostic Solana Observer — 16 novembre 2026

Les 12 dernières signatures de `logs/log.log.2026-11-15` ont toutes été récupérées par `getTransaction`, en `finalized`, puis rejouées hors réseau. **Aucun de ces 12 événements n'est un swap dont le champ `user` est l'un des wallets configurés.** La correction SellV2 seule ne pouvait donc pas produire de `Observed target trade` sur cet échantillon.

Preuves : [captures RPC](../tests/fixtures/), [manifeste et résultats attendus](last_12.json), [rapport du décodeur](replay_report.json), [provenance et empreintes SHA-256](provenance.json), [historique des wallets](wallet_history.json).

## Les 12 transactions

Toutes contiennent `6DQAGJT7VZPVBsuG4kn3AvpyHCEi7B2RFFvMZdbqQqqP` (cupsey) dans leurs clés globales. Aucune ne contient `gVDXhoGbePACvSqN7CZBtQXFW9eyJwsgudPEwSydAkx`. Le JSON donne les signatures complètes, programmes, utilisateurs et discriminateurs.

| Signature abrégée | Slot | Instruction réellement invoquée | Catégorie |
| --- | ---: | --- | --- |
| `3gPPvbpn…` | 469905307 | PumpSwap `multi_hop_swap` en CPI | `NOT_TARGET_OWNER` |
| `2GEPPNp1…` | 469905323 | Pump `buy_exact_quote_in_v3` | `NOT_TARGET_OWNER` |
| `4vg9aLUh…` | 469905323 | Programme tiers `BevFQ2…56A3`, aucun appel Pump/PumpSwap | `UNSUPPORTED_PROGRAM` |
| `4hgDzL3r…` | 469905390 | PumpSwap `multi_hop_swap` en CPI | `NOT_TARGET_OWNER` |
| `2nM4Z9UD…` | 469905432 | PumpSwap `multi_hop_swap` en CPI | `NOT_TARGET_OWNER` |
| `2xcEbGmc…` | 469905462 | PumpSwap `multi_hop_swap` en CPI | `NOT_TARGET_OWNER` |
| `2LgFuWwm…` | 469905710 | Pump `distribute_fee_to_holders` | `NOT_A_SWAP` |
| `Ax3VkZxD…` | 469905903 | Pump `distribute_fee_to_holders` | `NOT_A_SWAP` |
| `5krZFiVR…` | 469906130 | Pump `buy_exact_quote_in_v3` | `NOT_TARGET_OWNER` |
| `pBAJH2wK…` | 469906130 | Programme tiers `BevFQ2…56A3`, aucun appel Pump/PumpSwap | `UNSUPPORTED_PROGRAM` |
| `3wQ9nXjr…` | 469906316 | Pump `buy_exact_quote_in_v3` | `NOT_TARGET_OWNER` |
| `2WX6tB1Q…` | 469906791 | Pump `distribute_fee_to_holders` | `NOT_A_SWAP` |

Totaux : **7 `NOT_TARGET_OWNER`, 3 `NOT_A_SWAP`, 2 `UNSUPPORTED_PROGRAM`**, et zéro dans les trois autres catégories.

Dans l'ancien pipeline, les 3 achats V3 s'arrêtaient sur un discriminateur absent de la liste; les 3 distributions de frais aussi. Les 4 routes PumpSwap et les 2 appels tiers n'offraient aucune instruction de swap au programme Pump que le décodeur recherchait. Ces sorties renvoyaient silencieusement `None`. L'analyse des champs `user` apporte ensuite l'explication d'attribution : même avec des décodeurs V3/PumpSwap, les 7 swaps identifiés ne seraient pas ceux des wallets suivis.

Les 3 achats V3 ont pour `user` **`9ET25r6RLyYKwssaxVTv7Rvyy5UCWpDFv9uXEzFGQdVR`** (index 8, discriminateur `e1f7501ed5b38488`). Les 4 routes PumpSwap ont pour `user` **`4F2R4fPYnTFJtA2mu3UfT8nj6j1QM2ic1bKXVdBXEeGq`** (index 0 de `multi_hop_swap`, discriminateur `2b644913e9f66f94`). L'utilisateur de la route est identifié; ses deux jambes ne sont pas interprétées comme des trades Pump simples. Cupsey n'est pas le `user` de ces instructions. Dans les distributions de frais, sa présence parmi les comptes de distribution n'en fait pas un trader.

Le classement donne priorité à l'utilisateur réel non suivi, même si la variante n'a pas de décodeur de montants. La raison DEBUG conserve aussi cette limite de compatibilité. Si les vrais utilisateurs ci-dessus étaient suivis, les achats V3 seraient `UNSUPPORTED_INSTRUCTION` et les routes PumpSwap `UNSUPPORTED_PROGRAM`; les tests vérifient ces cas.

Le filtre TARGET exige la clé Pump dans les comptes globaux, sans prouver son invocation. Cela explique les appels tiers et les routes PumpSwap reçus sans appel Pump. Il exclut aussi les transactions PumpSwap sans cette clé. Son périmètre n'a pas été élargi.

## IDL et compatibilité

Sources officielles figées à `639b87fb45c3adeffa6f7c4a1bf0cb85e392bf22` : [IDL Pump](https://github.com/pump-fun/pump-public-docs/blob/639b87fb45c3adeffa6f7c4a1bf0cb85e392bf22/idl/pump.json), [IDL PumpSwap](https://github.com/pump-fun/pump-public-docs/blob/639b87fb45c3adeffa6f7c4a1bf0cb85e392bf22/idl/pump_amm.json). Le [snapshot diagnostique](../src/modules/decoder/pump_fun/instruction_layouts.json) conserve les empreintes sources, noms, discriminateurs et indices `user`. Identifier une disposition ne signifie pas prendre en charge ses montants.

| Programme / variante | Index `user` (base 0) | Décodage de montants actuel | Rencontrée ici |
| --- | ---: | --- | --- |
| Pump V1 `buy` / `sell` | 6 | Oui, événement SOL validé | Non |
| Pump `buy_exact_sol_in` | 6 | Non | Non |
| Pump V2 `buy_v2`, `buy_exact_quote_in_v2` | 13 | Non | Non |
| Pump V2 `sell_v2` | 13 | Oui, quote WSOL uniquement | Oui, C5 et historique gVDX |
| Pump V3 `buy_v3`, `sell_v3`, `buy_exact_quote_in_v3` | 8 | Non | Oui, `buy_exact_quote_in_v3` |
| PumpSwap `buy`, `sell`, `buy_exact_quote_in`, variantes V2 | 1 | Non | Oui, `buy_exact_quote_in` dans l'historique gVDX |
| PumpSwap `multi_hop_swap` | 0 | Non | Oui, 4 des 12 captures |

Pump : `6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P`. PumpSwap : `pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA`. Plusieurs discriminateurs sont identiques entre les programmes, avec des dispositions différentes : le programme fait partie de la clé de décodage. Le nom `BondingCurveV3` du wrapper tiers de la transaction C5 ne décrit pas l'instruction Pump appelée, qui est bien `sell_v2`.

## Rejeu SELL demandé

**`4bpRNnH6eAiEtCPL5fNwLgmi8N8p1maN4f7VT8WyU26X4bkR1b3zNJAoB7EPqc5bcPw8yUCvUcn5ZSU3DM1L6SjF`**, slot **469893144**, version **1**, est conservée dans `tests/fixtures/4bpRNnH.json`.

- CPI Pump `sell_v2`, discriminateur `5df6823ce7e940b2`.
- Champ `user` (index 13) : **`C5TUkUFKEJnR6XGVgw7dbGrVBEqJMPjk4WfQkg6zC18f`**.
- Mint : `A1mB5ybnvUG5bbEjr9HkGao6zxmr7pNQ9wvv7k2npump`; quote WSOL.
- L'événement confirme utilisateur, mint et SELL : **7 767 620,073187 tokens**, **0,298046456 SOL**, frais protocole + créateur **0,003725582 SOL**. Les tests vérifient ces valeurs exactes.
- Suivre C5 donne `OBSERVED_TRADE`. Les wallets configurés donnent `NOT_TARGET_OWNER`; cupsey est seulement dans les clés globales, absent de l'instruction Pump.

Plusieurs captures sont en version 1 : demander `maxSupportedTransactionVersion: 0` échoue. La collecte a utilisé **1**, `encoding: "json"`, `commitment: "finalized"`. Le rejeu projette les champs RPC utilisés par le décodeur vers les messages protobuf Yellowstone; il ne désérialise pas le message version 1 avec l'ancien SDK transactionnel du projet et ne reconstruit aucune transaction pour exécution.

## Wallets configurés et recommandation

L'examen supplémentaire porte sur les **10 dernières signatures de chaque adresse**, sans filtre de programme ni de succès. Ce petit échantillon ne couvre pas leur historique complet. [wallet_history.json](wallet_history.json) indique signatures, slots, dates UTC, erreurs et rôles.

**Cupsey `6DQAGJT7…qQqqP`** : aucun swap cible parmi les 12 événements reçus. Dans les 10 signatures supplémentaires, toutes au 16 novembre à 00:11:55 heure de Paris, il n'est jamais signataire ni le `user` des swaps identifiés. Ces dix transactions ont échoué et seraient exclues par `failed=false`. Sa présence globale ne valide pas le pipeline. Cela ne prouve pas qu'il ne trade jamais.

**`gVDXho…dAkx`** réalise effectivement ses propres ventes Pump. Sur ses dix dernières signatures (14 novembre, 23:10:37–23:18:10 heure de Paris), six `sell_v2` réussis lui sont attribués par le champ `user`; les quatre autres sont des achats PumpSwap d'autres utilisateurs. La vente enregistrée dans `tests/fixtures/gVDX-sell-v2.json`, signature **`44w8BgrCJ5wJ2z8Pyyb4NUCe6W887FbrXPVuB9mVPJQAYFwaA8bRakSJsYMapjvtNTHVpnDdusBVYZfm1U3jaQER`**, slot **469490243**, utilise cependant la quote **`XsqE9cRRpzxcGKDXj1BJ7Xmg4GRhZoyY1KpmGSxAWT2`**, différente de WSOL. Ce cas est désormais `UNSUPPORTED_INSTRUCTION`, utilisateur gVDX identifié. Interpréter ses unités comme des SOL donnerait un résultat erroné.

Pour une validation positive reproductible du SELL actuel, utiliser **C5 et la capture de rejeu**. Pour un prochain SELL en direct, C5 est un candidat confirmé par cette transaction historique, sans garantie d'activité future ni de variante compatible. Pour un vrai achat identifié ici, **9ET25…QdVR** est le bon utilisateur, mais ses achats V3 restent non pris en charge. Un BUY positif nécessite une capture réelle `buy` V1 d'un utilisateur connu ou une extension distincte et testée du décodage V3. **Aucun BUY compatible n'est revendiqué sur ces preuves.** Aucun wallet configuré n'a été changé et aucune transaction d'essai n'a été envoyée.

## Instrumentation et reproduction

Chaque événement reçu compte une fois dans une catégorie exclusive, avant déduplication des trades : les compteurs incluent les relivraisons gRPC. Le résumé INFO apparaît toutes les **60 secondes**, même sans trafic et pendant les reconnexions. Il est cumulé depuis le démarrage. Les six catégories demandées sont présentes.

Priorité d'agrégation : trade complètement validé, erreur de décodage, utilisateur non suivi, instruction non prise en charge, programme non pris en charge, non-swap. Toute erreur de décodage supprime les résultats partiels. Plusieurs swaps cibles sont rejetés explicitement car l'interface existante représente un seul trade. Les détails par instruction restent visibles.

Les rejets DEBUG incluent signature, slot, wallets ayant déclenché le filtre, utilisateur réel si identifié, programme, discriminateur hexadécimal, nom, position outer/inner et motif précis. Les clés sont résolues dans l'ordre statiques → ALT writable → ALT readonly. L'attribution utilise exclusivement `user`, sans repli sur le fee payer ou les comptes globaux. Les événements sont recoupés sur utilisateur, mint et sens; les logs sont acceptés seulement lorsque Pump est le programme actif. Les self-CPI Anchor d'événement ne sont pas des swaps supplémentaires. Seul le préfixe historique stable de `TradeEvent` est utilisé; les extensions V3/PumpSwap ne sont pas prétendues décodées.

```powershell
cargo test --locked --offline
cargo clippy --locked --offline --lib --bin copy-trade --tests --examples --all-features -- -D warnings
cargo fmt --all -- --check
cargo run --locked --offline --example diagnose_transactions
```

Vérifications effectuées avec Rust 1.88 dans le conteneur existant : **17 tests réussis** (12 de rejeu/non-régression, 4 unitaires, 1 d'intégration), Clippy sans avertissement et format vérifié. Le rejeu ne charge pas `.env`, ne contacte pas le réseau et n'utilise aucun signer. Les tests vérifient aussi le refus de démarrage avec `OBSERVE_ONLY=false` et le refus de soumission.

Pour les détails au prochain démarrage :

```dotenv
OBSERVE_ONLY=true
RUST_LOG=info,copy_trade::modules::decoder=debug,yellowstone_grpc_client=info
```

Le processus déjà lancé n'a pas été redémarré. La validation est un rejeu de données réelles et des tests hors réseau, pas une nouvelle session gRPC instrumentée. Aucune règle de trading, aucun paper trading, aucune clé privée, aucune signature ni soumission n'a été ajouté.

Pour régénérer le snapshot IDL, télécharger `idl/pump.json` et `idl/pump_amm.json` depuis la révision officielle indiquée dans ce dossier, puis exécuter `python diagnostics/snapshot_idl.py`. Les IDL brutes ne sont pas nécessaires à l'exécution.
