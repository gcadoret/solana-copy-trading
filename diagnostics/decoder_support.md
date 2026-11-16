# Décodage en observation seule — variantes et rejeux

Le critère de réussite est couvert par une capture réelle confirmée d'un wallet configuré : **`44w8BgrCJ5wJ2z8Pyyb4NUCe6W887FbrXPVuB9mVPJQAYFwaA8bRakSJsYMapjvtNTHVpnDdusBVYZfm1U3jaQER`**, slot **469490243**, fixture `gVDX-sell-v2.json`. Le résultat est `OBSERVED_TRADE`, SELL attribué à **`gVDXhoGbePACvSqN7CZBtQXFW9eyJwsgudPEwSydAkx`**, jamais à cupsey.

Quantité : **7 554 762,635697** tokens `2E5B4jyM88vmWnaDvsWCgCyR2MDYT88Cjhs1As4Vpump`. Montant émis par l'événement : **0,10199863** en quote **`XsqE9cRRpzxcGKDXj1BJ7Xmg4GRhZoyY1KpmGSxAWT2`**, à **8 décimales**. Frais émis dans cette même devise : protocole **0,00096899**, créateur **0,00101999**, buyback **0,00048449**, holder rewards **0,00101999**, cashback **0**. Chaque champ est vérifié exactement dans le test. Les composantes restent séparées : aucune hypothèse de somme, de double comptage ou de montant net n'est imposée; le cashback est une composante distincte, pas un coût additionné.

## Support actuel

| Variante Pump | Disposition mint/user (base 0) | Validation |
| --- | --- | --- |
| `buy`, `sell` V1 | 2 / 6 | Support existant conservé, événement SOL |
| `sell_v2` | 1 / 13, quote 2 | Captures réelles SOL C5 et non-SOL gVDX |
| `buy_exact_quote_in_v3` | 1 / 8, quote 2 | Capture réelle `2GEPPNp1…Red5JQHmo`, slot 469905323 |
| `buy_v3`, `sell_v3` | 1 / 8, quote 2 | Rejeux de schéma dérivés explicitement de la capture V3; aucune capture historique distincte de ces deux discriminateurs n'est revendiquée |

L'achat réel V3 est attribué à `9ET25r6RLyYKwssaxVTv7Rvyy5UCWpDFv9uXEzFGQdVR` lorsqu'il est fourni comme cible du rejeu : **65 476 233,00346** tokens contre **4,938271604 SOL**. Ce wallet n'a pas été ajouté à la configuration. Les 12 transactions du diagnostic initial restent correctement rejetées pour les deux wallets réellement configurés : le support technique d'une variante ne change pas son propriétaire.

Les dispositions et extensions Borsh proviennent de l'[IDL Pump officielle figée](https://github.com/pump-fun/pump-public-docs/blob/639b87fb45c3adeffa6f7c4a1bf0cb85e392bf22/idl/pump.json), déjà collectée lors du diagnostic. Après le préfixe stable de `TradeEvent`, le parseur tient compte de la chaîne `ix_name` et du vecteur `Shareholder` de taille variable pour trouver `quote_mint`, `quote_amount` et les frais étendus. Les lectures sont bornées; un événement tronqué, un mint de quote différent ou des décimales de quote absentes produisent `DECODE_ERROR`. La quote nulle de l'événement officiel est acceptée uniquement pour le SOL/WSOL de l'instruction.

## Attribution et normalisation

L'identité reste le champ `user` de l'instruction correspondant au programme et au discriminateur, y compris en CPI et via les clés ALT. L'événement doit confirmer ce même utilisateur, le token et le sens. La devise de cotation de l'événement doit également correspondre à l'instruction. Aucun repli sur le fee payer, les comptes globaux ou les variations globales de soldes n'est utilisé.

Les résultats et les logs d'observation contiennent wallet, mint du token, action, quantité, mint et décimales de quote, montant de quote, composantes de frais en quote, signature et slot. Les frais réseau sont explicitement `network_fee_sol`. Le prix est en unités de quote par token. Les anciens champs internes `sol_amount` et `trade_fee`, requis par des composants historiques inactifs, restent à zéro pour les quotes non-SOL et ne sont plus utilisés pour journaliser le montant observé. Aucune conversion de devise n'est faite.

## PumpSwap et limites restantes

Les captures examinées montrent des appels PumpSwap, mais aucun dont le véritable `user` soit l'un des wallets configurés. Le support des montants PumpSwap n'est donc pas activé dans cette étape. Les noms, utilisateurs et raisons de rejet restent identifiés. `buy_v2`, `buy_exact_quote_in_v2` et `buy_exact_sol_in` restent également non pris en charge; les discriminateurs inconnus gardent leur diagnostic.

Les transactions avec plusieurs swaps cibles restent rejetées explicitement. Les métadonnées de quote doivent être présentes dans les balances RPC/gRPC, sauf pour WSOL dont les 9 décimales sont fixes. Les tests de schéma BuyV3/SellV3 ne remplacent pas une preuve de leur usage en direct par les wallets configurés. Le support des variantes est volontairement limité aux dispositions décrites ici.

## Vérification et reproduction

```powershell
cargo test --locked --offline
cargo clippy --locked --offline --lib --bin copy-trade --tests --examples --all-features -- -D warnings
cargo fmt --all -- --check
cargo run --locked --offline --example diagnose_transactions
```

Vérifications exécutées dans le conteneur Rust 1.88 : **19 tests réussis**, Clippy sans avertissement et format vérifié. L'exemple rejoue les 12 captures initiales puis la vente gVDX avec les deux wallets configurés : **13 événements, dont 1 `OBSERVED_TRADE`**. Il émet le trade normalisé. Voir [le rapport positif enregistré](supported_replay_report.json). Les captures originales et leurs empreintes sont conservées.

Les tests couvrent les quantités exactes, les variantes V3, les quotes non-SOL, les événements d'un autre utilisateur, le fee payer distinct, les CPI/ALT et les erreurs de quote. Le réseau Yellowstone, le filtre et la reconnexion ne sont pas modifiés. Les compteurs et rejets sont conservés. `OBSERVE_ONLY=true` reste obligatoire; aucun signer, envoi, trading réel ou paper trading n'est activé. Le processus actif n'a pas été redémarré : la validation porte sur le rejeu hors réseau.
