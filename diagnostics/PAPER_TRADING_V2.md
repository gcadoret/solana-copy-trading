# V2 — comptabilité virtuelle indépendante

Le module `src/paper_trading` consomme les swaps attribués par le décodeur. Il ne dépend ni des builders de transactions, ni d'un signer, ni des anciens services d'exécution. `OBSERVE_ONLY=true` reste obligatoire, même pour la CLI paper. Aucun portefeuille réel, signature, simulation RPC signée ou soumission n'est utilisé.

## Paramètres et mise en route

```dotenv
OBSERVE_ONLY=true
PAPER_TRADING_ENABLED=true
PAPER_INITIAL_BALANCE_USDC=1000
PAPER_BUY_AMOUNT_USDC=25
PAPER_MAX_OPEN_POSITIONS=5
PAPER_SLIPPAGE_PERCENT=1
PAPER_EXECUTION_DELAY_SECONDS=2
PAPER_ESTIMATED_FEE_BPS=100
PAPER_NETWORK_FEE_SOL=0.000005
PAPER_MAX_PRICE_AGE_SECONDS=15
```

Le budget BUY est un **notionnel de 25 USDC**, auquel s'ajoutent les frais simulés. Le solde initial est fictif. Les paramètres sont figés avec le portefeuille PostgreSQL : changer `.env` ne réinitialise pas un portefeuille existant et ne remplace pas ses paramètres. Pour une nouvelle expérience, utiliser un autre schéma PostgreSQL isolé; ne pas supprimer les tables d'un portefeuille à conserver.

`PAPER_DATABASE_URL` permet un rôle et un schéma dédiés, sinon `DATABASE_URL` est utilisé. Exemple sans secret réel :

```dotenv
PAPER_DATABASE_URL=postgresql://paper_user:password@db:5432/copytrade?options=-csearch_path%3Dpaper_v2
```

**Sur cet environnement**, l'authentification du rôle historique `copytrade` depuis l'application a été refusée. Son mot de passe n'a pas été changé. Un rôle `paper_v2` et un schéma `paper_v2` ont été créés dans la base existante; leur URL est enregistrée exclusivement dans `.env` ignoré par Git. Le rôle ne possède pas de droit de création de schémas hors de son schéma après les tests. Le drapeau paper et les six paramètres demandés ont été ajoutés à `.env`. Aucun service n'a été redémarré pendant l'intervention.

Depuis PowerShell, pour prendre en compte le nouvel environnement du service :

```powershell
docker compose config -q
docker compose up -d --no-deps --force-recreate app
docker compose logs -f app
```

L'image existante contient le toolchain Rust et les sources sont montées dans `/app`; le service exécute `cargo run --locked`. Sur une machine fraîche, construire l'image avec `docker compose up --build -d`. Ne pas lancer simultanément deux collecteurs live paper pour le même portefeuille : l'idempotence financière reste protégée, mais les gaps et l'ordre de réception deviendraient difficiles à interpréter.

## Modèle d'exécution et de devises

La réception enregistre d'abord la source et un ordre `PENDING` dans PostgreSQL. Son échéance est réception locale + délai configuré, et non l'heure estimée du bloc. Un worker indépendant du flux gRPC traite les ordres échus environ toutes les deux secondes, y compris pendant une déconnexion Yellowstone. L'heure de traitement réelle et les horodatages des prix sont conservés. Le délai effectif peut dépasser deux secondes, notamment pendant les requêtes HTTP ou un redémarrage; aucun prix du passé n'est inventé pour rattraper cette latence.

La source publique sans clé est [DEX Screener, endpoint tokens v1](https://docs.dexscreener.com/api/reference), interrogée uniquement en GET. Elle fournit `priceUsd`. Le moteur retient une paire Solana dont le mint de base correspond exactement au mint demandé, avec au moins 10 000 USD de liquidité et une activité dans les cinq dernières minutes, puis choisit la plus liquide. Il demande séparément le prix USD d'USDC, de SOL, du token et de la quote réelle. **Le prix en USDC est prix USD du token / prix USD d'USDC**; USDC n'est pas supposé valoir un dollar. Le mint et les décimales des actifs viennent des événements normalisés, jamais du symbole.

Les cotations doivent être positives, récupérées après l'échéance de l'ordre, pas dans le futur, et âgées de moins de 15 secondes au traitement. Une quote manquante n'est jamais traitée comme USDC ou SOL. Une erreur HTTP, un token absent, une quote introuvable ou un prix trop ancien produit `SKIPPED_UNPRICED`, sans débit ni quantité fabriquée. Le worker ne réessaie pas plus tard cet ordre rejeté pour le faire artificiellement apparaître rentable.

**Limite de la source :** l'horodatage est celui de récupération de l'API, pas celui du dernier prix de marché. L'API ne fournit pas ici de timestamp précis par tick. Le filtre d'activité à cinq minutes réduit les paires inactives mais ne garantit pas une fraîcheur de marché de quinze secondes. Ces cotations sont des estimations indicatives, pas des devis exécutables ni une reconstitution fiable du prix accessible deux secondes après le trader. Une source horodatée plus précise pourra être substituée si nécessaire; aucun abonnement payant n'a été ajouté.

Le slippage est défavorable : prix BUY × (1 + pourcentage), prix SELL × (1 − pourcentage). Il ne prétend pas simuler une courbe AMM ni la profondeur du marché. La quantité est tronquée aux décimales du token; les cash-flows sont comptabilisés à six décimales USDC, les frais arrondis vers le haut et les recettes de vente vers le bas. Les reliquats d'arrondi sont conservateurs.

Les frais paper sont **un modèle explicite indépendant** : 100 points de base du notionnel, plus 0,000005 SOL converti via SOL/USD et USDC/USD. Ils sont configurables, sans prétendre reproduire les frais exacts du protocole, un tip ou la priorité réseau futurs. Les frais observés du trader sont conservés dans la source et valorisés séparément dans `reference_usdc`; ils ne sont jamais ajoutés aux frais paper. Cashback, frais créateur, buyback et holder rewards observés ne sont pas arbitrairement additionnés pour former un coût de copie. Aucun double prélèvement de ces composantes n'est effectué.

## Inventaire du trader et ventes

Une position virtuelle est séparée par **wallet + mint**. Plusieurs BUY renforcent cette position, sans consommer un nouvel emplacement. La limite de cinq positions s'applique globalement. Le coût inclut les frais d'achat. Une vente ne peut porter que sur une quantité virtuelle détenue.

L'inventaire initial du trader est **inconnu**, même après son premier BUY observé : il pouvait déjà détenir des tokens. Le moteur ne déduit pas son inventaire complet des seuls comptes globaux ou des comptes token présents dans une transaction. Sans base fiable, un SELL est `SKIPPED_UNKNOWN_INVENTORY`.

Pour fournir explicitement une base complète et documentée, depuis une mesure publique de tous les comptes du wallet pour ce mint, au slot correspondant :

```powershell
docker compose exec app cargo run --locked --bin copy-trade -- paper seed-inventory WALLET MINT QUANTITE SLOT "provenance-de-la-mesure-complete" complete
```

Cette commande est une déclaration de données pour la simulation, pas une requête blockchain ni une opération financière. Ne pas entrer zéro par défaut. Une base plus ancienne que les événements déjà traités est refusée. Après une base connue, les BUY augmentent l'inventaire et chaque SELL donne la fraction quantité source / inventaire avant vente, appliquée à la position virtuelle. Le coût de revient est alloué à la quantité réellement vendue. Les gains des positions ouvertes restent non réalisés.

Chaque déconnexion, redémarrage ou événement cible non décodable invalide les inventaires reconstruits, sans supprimer les positions ou le cash virtuels. Les sources d'un slot antérieur au dernier slot traité sont rejetées. Les ordres persistés restent exécutables après redémarrage au prix alors disponible, jamais rétroactivement à un prix inventé.

**Limite importante :** le filtre Yellowstone actuel ne couvre pas tous les transferts de tokens ni tous les protocoles. Une base d'inventaire reste conditionnelle à l'absence de transferts ou d'opérations invisibles entre les événements suivis. Les trous détectés invalident la base; les transferts invisibles ne peuvent pas tous être détectés. Les ventes proportionnelles ne doivent pas être présentées comme certaines si cette hypothèse n'est pas établie. Une future source d'inventaire complet et horodaté améliorerait ce point.

## Persistance et idempotence

Migration dédiée : `migrations/2026-11-16-120000_paper_trading/{up,down}.sql`. Tables préfixées `paper_` :

- `state` : état comptable faisant autorité, paramètres et file d'ordres durable;
- `settings`, `wallets`, `sources`, `orders` : expérience, cibles, événements et décisions;
- `positions`, `movements` : positions et journal de cash;
- `valuations`, `inventory_baselines` : résumés avec prix de référence et bases d'inventaire déclarées.

L'initialisation paper applique uniquement cette migration dédiée avec `CREATE TABLE IF NOT EXISTS`; elle ne relance pas les migrations historiques d'exécution. La transaction Diesel verrouille la ligne du portefeuille avec `FOR UPDATE`, puis met à jour état, source, ordre, positions et mouvements dans le même commit. Une erreur annule la transaction entière. La clé est **signature + chemin d'instruction + wallet**, avec contrainte primaire; deux réceptions concurrentes ne peuvent pas débiter deux fois.

Le décodeur fournit désormais une collection de swaps et leur chemin original. Plusieurs swaps distincts dans une même transaction sont transmis au moteur avant la déduplication des logs par signature. Les événements ambiguës (notamment plusieurs swaps impossibles à associer sans équivoque à leurs événements) restent rejetés explicitement. L'ancienne interface unitaire reste disponible pour les transactions contenant un seul trade.

La file conserve l'ordre de réception pour les échéances égales. Les décisions de rejet sont durables et idempotentes. Un échec de persistance bloque la consommation paper et est réessayé; les erreurs ne déclenchent pas un débit en mémoire non durable. Le worker réessaie ses transactions comptables après une erreur DB.

**Limites :** le serveur Yellowstone n'est pas transformé en archive persistante. Un crash avant l'enregistrement d'une source ou des événements pendant une coupure peuvent rester perdus (`from_slot=None`); aucun backfill n'est prétendu. La conservation PostgreSQL empêche les réexécutions des sources déjà enregistrées. Le modèle d'état JSON et les projections relationnelles privilégient la simplicité V2; ils ne sont pas optimisés pour des millions d'ordres.

## Consultation et performances

```powershell
docker compose exec app cargo run --locked --bin copy-trade -- paper wallet
docker compose exec app cargo run --locked --bin copy-trade -- paper operations
```

`wallet` affiche le portefeuille persistant et la dernière valorisation enregistrée avec son horodatage; une ancienne valorisation n'est pas un cours actuel. `operations` affiche les cinquante dernières décisions. Aucune interface web n'est créée.

Logs : `Paper order decision; virtual funds only`, `Paper portfolio summary; indicative valuation`, et erreurs explicites de prix/persistance. Le résumé est enregistré environ chaque minute : cash USDC, valeur des positions cotables, nombre de positions non valorisables, capital cotable, réalisé, latent, net après frais déjà débités, nombre de BUY/SELL, rejets par motif, données par wallet, drawdown observé et taux de positions closes gagnantes lorsque calculable.

S'il manque le prix d'une position ouverte, `reliable=false`, le P&L net global et le drawdown courant sont absents, et seule la partie cotable est affichée. Les valeurs ouvertes sont des marks indicatifs, sans frais de liquidation futurs. Le drawdown provient des marks disponibles, pas d'un historique de prix continu; le taux de réussite porte sur les positions wallet/mint closes cumulées, pas sur chaque ordre individuel. `gap_count` signale les interruptions de couverture. Les P&L par wallet séparent réalisé et latent cotable, avec les positions non cotables.

## Rejeu, tests et exemple

```powershell
docker compose exec app cargo test --locked --offline
docker compose exec app cargo clippy --locked --offline --lib --bin copy-trade --tests --examples --all-features -- -D warnings
docker compose exec app cargo fmt --all -- --check
docker compose exec app cargo run --locked --offline --example paper_replay
```

Le rejeu est indépendant de `.env`, de PostgreSQL et du réseau. Il décode la capture réelle du BUY cupsey `2G7fjod…mX5pdK6`, puis utilise **des prix différés synthétiques explicitement étiquetés** : ils servent à vérifier le moteur, jamais à revendiquer la rentabilité passée du trade. [Exemple de portefeuille produit](paper_example_portfolio.json) : 1 000 USDC au départ, 25 USDC de notionnel, 0,250500 USDC de frais simulés, **974,749500 USDC de cash**, une position ouverte et zéro P&L réalisé.

Une seconde validation a été exécutée avec **des prix publics réellement récupérés après le délai**, pour les quatre mints de la capture :

```powershell
docker compose exec app cargo run --locked --offline --example paper_replay -- --public-prices
```

Ce mode effectue des lectures HTTP publiques; `--offline` ne concerne ici que Cargo. Il rejoue une source historique comme reçue maintenant : **ce n'est pas le prix historique de l'achat cupsey ni un nouveau trade live**. Le [résultat enregistré](paper_public_price_replay.json) contient un ordre `FILLED`, un cash de **974,749647 USDC**, une position cotable, zéro réalisé, les prix, leurs sources et horodatages. Ce résultat valide l'accès au fournisseur et les calculs sans polluer le portefeuille PostgreSQL live. Les faibles liquidités ne garantissent pas qu'un achat réel de même taille serait exécuté au prix simulé.

Les tests couvrent achats, renforcement, ventes partielles/complètes, solde, limite de positions, frais/slippage, quote non-SOL, dépeg USDC, prix absents/périmés/pré-délai, doublons, chemins d'instructions distincts, reprise, trous du flux et absence de dépendance d'exécution. Les tests historiques précédents restent conservés. Le test PostgreSQL est ignoré dans la suite sans base et a été exécuté séparément dans un schéma temporaire : BUY cupsey, concurrence, rollback, réouverture et conservation du solde/paramètres. Le schéma temporaire est supprimé après le succès.

Résultats : **32 tests réussis dans la suite standard, plus 1 test PostgreSQL exécuté séparément**, soit 33 vérifications réussies. Clippy sur lib/binaire/tests/examples avec `-D warnings`, formatage, configuration Compose, CLI portefeuille/opérations et les deux modes de rejeu ont été vérifiés. Le portefeuille PostgreSQL réel de simulation est initialisé à **1 000 USDC**, sans ordre; les exemples de remplissage sont isolés en mémoire ou dans le schéma de test supprimé.

Le worker paper n'a pas été déployé sur Proxmox et le service live existant n'a pas été redémarré. La validation livrée est le branchement compilé, les tests, le rejeu et la persistance PostgreSQL; une rentabilité live et un remplissage au marché réel ne sont pas revendiqués.
