# Validation de l'activité réelle — 16 novembre 2026

**Le premier événement live est déjà obtenu.** Le fichier `logs/log.log.2026-11-16` contient deux BUY `Observed target trade; execution is disabled` pour cupsey. Le dernier résumé consulté, à **09:03:20 heure de Paris**, affiche **16 événements, 2 observés, 2 NOT_TARGET_OWNER, 2 UNSUPPORTED_PROGRAM, 10 NOT_A_SWAP, 0 UNSUPPORTED_INSTRUCTION et 0 DECODE_ERROR**. Le zéro provenait donc d'une observation antérieure de la session, avant les achats.

Aucun code de production, filtre, paramètre réseau, conteneur, wallet configuré ou valeur d'OBSERVE_ONLY n'a été modifié pendant cet audit. Aucun nouveau décodeur ni test n'a été ajouté. Les seules requêtes blockchain étaient des lectures publiques. Aucun appel Docker n'a été effectué.

## Preuves BUY et SELL

| Preuve | Véritable propriétaire | Résultat et montants |
| --- | --- | --- |
| BUY live, **16/11 08:59:49 Paris**, slot **470056502**, signature `2G7fjodseoAf6kkYJd9Cjxb1wB3P6fVoP68TMZe33D7Yc4E1fsZjCPpbR1fL9uPT9DgL5ujVucYYzTPm8mX5pdK6` | `6DQAGJT7VZPVBsuG4kn3AvpyHCEi7B2RFFvMZdbqQqqP` | 33 453 335,291151 tokens `E7PmiRVuAABqtjYh48KEr2gUbDVFsceqrf2iqvzYpump`, contre **734,391678** unités de quote `6p6xgHyF7AeE6TZkSmFsko444wqoP15icUSqi2jfGiPN`, 6 décimales |
| BUY live, **16/11 09:01:22 Paris**, slot **470056927**, signature `5Jr2VpcJ3D8hwmDbbi2RHUf2BifJVWLAuA3BuNKGYE8YN96EePHQUMxoVHUjz4DkYSaTaXXYyYpCU7zf8afozc4k` | Même propriétaire | 1 842 525,921435 du même token, contre **73,512951** de la même quote |
| SELL historique déjà rejoué, **14/11 23:10:40 Paris**, slot **469490243**, signature `44w8BgrCJ5wJ2z8Pyyb4NUCe6W887FbrXPVuB9mVPJQAYFwaA8bRakSJsYMapjvtNTHVpnDdusBVYZfm1U3jaQER` | `gVDXhoGbePACvSqN7CZBtQXFW9eyJwsgudPEwSydAkx` | 7 554 762,635697 tokens `2E5B4jyM88vmWnaDvsWCgCyR2MDYT88Cjhs1As4Vpump`, contre **0,10199863** quote `XsqE9cRRpzxcGKDXj1BJ7Xmg4GRhZoyY1KpmGSxAWT2`, 8 décimales |

Les deux BUY ont été relus par RPC en **finalized**, `meta.err=null`. Le champ `user` de l'instruction Pump V3 (index 8) et celui du TradeEvent désignent cupsey; mint, sens et quantités brutes de l'événement correspondent aux logs. Ce sont donc des événements exécutés par le décodeur live actuel, pas des validations ajoutées par un script d'audit. Le SELL dispose déjà d'un rejeu Rust positif et d'assertions de quantités/frais dans la suite existante. Aucun nouveau test n'a été nécessaire.

Preuves conservées : [logs extraits](live_log_evidence.json), [vérification brute des BUY](live_evidence.json), [captures RPC](transactions/), [empreintes des captures](capture_hashes.json), [rejeu SELL existant](../supported_replay_report.json). Aucune quote n'est exprimée en SOL par conversion implicite. Les signatures ci-dessus peuvent être retrouvées dans un explorateur Solana ou avec `getTransaction` en version maximale 1.

## Activité et limites de l'échantillon

Lecture des **100 dernières signatures par adresse** pour les deux wallets configurés et trois anciens candidats. Les transactions échouées ne sont pas comptées comme swaps exécutés. Les 71 succès gVDX et l'unique succès cupsey de ces fenêtres ont été capturés et inspectés. Les vrais swaps sont attribués au champ `user` des instructions Pump/PumpSwap, jamais à une simple mention, au signataire seul ou au fee payer. Les chiffres sont des comptes d'instructions de swap; les cas trouvés correspondent chacun à une transaction.

| Wallet | Fenêtre des 100 signatures, heure de Paris | Échecs | Vrais BUY / SELL Pump identifiés |
| --- | --- | ---: | --- |
| Cupsey `6DQAG…qQqqP` | 16/11 **09:03:55–09:03:58**, seulement 3 secondes | 99 | 0 / 0 dans ces 100 dernières mentions; **au moins 2 BUY réels séparément confirmés dans les logs à 08:59 et 09:01** |
| `gVDX…dAkx` | 14/11 **23:05:22** au 16/11 **04:36:34** | 29 | **2 BUY et 54 SELL** sur la fenêtre, exclusivement Pump : 2 `buy_exact_quote_in_v3`, 54 `sell_v2` |

Pour gVDX, les 100 signatures remontent avant le début de la fenêtre **15/11 09:04 → 16/11 09:04 Paris** : cette période de 24 h est entièrement couverte par l'historique d'adresse retourné. On y identifie **1 BUY et 19 SELL réels**, tous Pump, avec la dernière vente à **04:24:43 Paris**, signature `4sZcJMs83vzuGSmt5BTCqFM3dYVS6c4GrQEh6qzXdvSib5F7cD3HtyWF1RngK9UheGNVYu7nrznXahCHkWoUgxgk`, slot **469979685**. L'achat correspondant est à **04:24:37**, signature `4SwnpM2nQ5teg7DAnzUDzqjfUGk9MDmXXdhH1z5BwoDhU6bYJoVbjQWHS5Acg46ErYFVrwAv3pUtbxY1P5UeuqzB`.

Les 15 autres succès gVDX de l'échantillon ne contiennent pas de swap Pump/PumpSwap dont il est le `user`; les transactions signées restantes concernent des paiements/transferts. Des achats PumpSwap mentionnent gVDX mais appartiennent à d'autres utilisateurs. **Aucun swap PumpSwap propre à gVDX n'a été trouvé.** Les variantes de ses swaps sont dans la liste supportée; ce constat de disposition ne signifie pas que les 56 captures ont toutes été exécutées à nouveau par le décodeur Rust. Une ancienne transaction présente notamment des logs tronqués : on conserve cette limite de preuve au lieu de la déclarer décodable sans rejeu.

Pour cupsey, les 100 signatures sont saturées de bruit et ne permettent aucun total journalier fiable. Le succès de cette fenêtre est une distribution de frais, sans swap propre. Il serait erroné d'en conclure que cupsey ne trade pas : les deux BUY live finalisés prouvent le contraire quelques minutes auparavant. Son activité réelle ne peut pas être estimée à partir du seul nombre de mentions.

Les compteurs et listes complètes sont dans [summary.json](summary.json), reproductibles hors réseau avec `python diagnostics/activity-2026-11-16/analyze.py`. Cet outil inspecte les captures avec le snapshot IDL officiel déjà collecté; il ne remplace pas un rejeu du décodeur Rust. Le champ de vérification via Program data n'examine pas les autres canaux d'événement et ne constitue pas à lui seul une classification du décodeur.

## Choix des wallets

**Conserver les deux adresses actuelles pour cette validation.** Cupsey est actif et vient de produire deux vrais BUY observés; gVDX a réellement effectué un BUY et 19 SELL dans les 24 h analysées. Leurs variantes Pump sont déjà couvertes. Une nouvelle activité future n'est pas garantie : gVDX intervient par rafales et sa dernière rafale précède de plusieurs heures la session live qui a produit les BUY cupsey.

Les anciens candidats ont aussi été contrôlés, sans les confondre avec leurs mentions récentes :

- `9ET25r6RLyYKwssaxVTv7Rvyy5UCWpDFv9uXEzFGQdVR` : 94 échecs parmi ses 100 dernières signatures; les 6 succès inspectés ne sont pas des swaps Pump/PumpSwap propres. On voit des transferts, fermetures de comptes et appels tiers. Son ancien BUY prouvé ne suffit pas à promettre une activité compatible immédiate.
- `C5TUkUFKEJnR6XGVgw7dbGrVBEqJMPjk4WfQkg6zC18f` : 12 succès récents inspectés parmi 100 signatures, sans swap Pump/PumpSwap propre. Une opération signée est `CreateLimitOrder`, pas une exécution de swap. Son ancien SELL reste une preuve historique, pas une preuve d'exécutions fréquentes maintenant.
- `4F2R4fPYnTFJtA2mu3UfT8nj6j1QM2ic1bKXVdBXEeGq` : 12 succès récents inspectés parmi 100 signatures; aucune instruction Pump/PumpSwap ne le désigne comme trader. Sa dernière mention correspond notamment à une distribution de frais.

Le remplacement n'est donc pas nécessaire pour obtenir le premier résultat live. Proposer deux nouvelles adresses comme « traders actifs compatibles » sur ces seules mentions serait injustifié. Les deux adresses publiques justifiées pour cette étape sont bien celles déjà configurées, avec les signatures récentes ci-dessus.

## Filtre Yellowstone

Le filtre actuel impose `failed=false`, au moins une adresse de `FOLLOW_WALLETS` via `account_include`, et **la présence globale du programme Pump** via `account_required=[6EF8…F6P]`.

- Les BUY cupsey et les vrais swaps Pump gVDX inspectés passent ces conditions : aucun de ces swaps réels gVDX n'est exclu par l'exigence Pump.
- Les transactions **PumpSwap seules**, sans clé Pump, seraient exclues avant décodage. C'est une limitation réelle de périmètre.
- Mais dans les captures inspectées des wallets configurés, les appels PumpSwap exclus ne sont pas leurs propres swaps. Exemple : `3gVBndXBPitSpQhg99LLu9wCp9TfPr9T8UuXDNzwwwqo5iaMQXxKveD8i3yh1pvgJYv7rQgKYwcHRS8F2ubXoRuE`, qui mentionne gVDX, est un achat d'un autre utilisateur.
- Le filtre global peut aussi recevoir une distribution de frais ou un appel tiers : il ne prouve pas que Pump a été invoqué, ni que le wallet a tradé. Les rejets actuels sont nécessaires.

**Aucune modification de filtre n'est justifiée pour expliquer le zéro actuel, puisqu'il est déjà passé à deux avec le filtre existant.** Une extension PumpSwap ne devrait être décidée qu'après capture d'un swap PumpSwap propre à une cible choisie.

## Validation live observable, sans changement d'environnement

1. Conserver `FOLLOW_WALLETS` et `OBSERVE_ONLY=true`. Aucun redémarrage ou changement de Docker/réseau n'est requis pour constater les preuves déjà présentes.
2. Lire les logs existants, et distinguer les nouveaux événements des anciennes lignes :

   ```powershell
   Get-Content .\logs\log.log.2026-11-16 -Tail 100 -Wait |
     Select-String 'Observed target trade|Cumulative Yellowstone decode summary|Received Yellowstone transaction event'
   ```

   Utiliser le nouveau fichier quotidien lors de la rotation UTC. Le dernier compteur connu est **2**, pas zéro. Après un redémarrage futur, le compteur repart de zéro; une relivraison de signature ne constitue pas un nouveau trade.

3. Attendre une nouvelle signature d'un véritable trader suivi. Le résultat positif attendu est `Observed target trade; execution is disabled`, `status=Success`, action Buy/Sell, wallet exactement égal au champ `user`, token, quote et montants explicites. Le prochain résumé cumulé doit augmenter `OBSERVED_TRADE` sans hausse correspondante de `DECODE_ERROR` pour cette signature.
4. Pour une signature nouvellement observée, consulter `getTransaction` avec `encoding=json`, `maxSupportedTransactionVersion=1`, `commitment=finalized`. Recouper slot, `meta.err=null`, programme/discriminateur, compte `user` et identité/montants du TradeEvent. Ne pas valider seulement le fee payer ou une variation globale de solde.
5. Si une transaction réelle de la cible est visible sur la chaîne mais absente de `Received Yellowstone transaction event`, vérifier d'abord si elle passe le filtre actuel et si la session couvrait son slot. Si elle a été reçue mais rejetée, utiliser la catégorie et la raison de décodage existantes. Une transaction antérieure à la session ne sera pas récupérée automatiquement : le code emploie `from_slot=None`.

La configuration locale actuelle est au niveau INFO : elle affiche les trades et les résumés, mais pas les raisons DEBUG détaillées. Aucun niveau de log n'a été changé dans cet audit. L'absence de détails DEBUG ne signifie donc pas absence de classification. Un flux sans nouveaux événements mérite de vérifier d'abord la dernière heure réellement écrite dans le fichier; ne pas confondre un ancien résumé avec le compteur courant.

## Conclusion

**Le premier `OBSERVED_TRADE` live réel et correctement attribué est atteint, deux fois, pour cupsey.** L'explication actuelle est principalement l'observation d'un compteur ancien, le bruit des mentions et l'activité discontinue des wallets. Le décodage BUY/SellV2 non-SOL est prouvé par les résultats existants; aucune erreur de décodage n'apparaît dans le dernier résumé live. Le filtre a une limite PumpSwap réelle, mais aucun swap PumpSwap propre aux cibles inspectées ne démontre qu'elle cause les rejets actuels. Aucun développement générique supplémentaire n'est nécessaire pour cette validation.
