# Paper Observatory — dashboard V2

Interface React/TypeScript/Vite et API Fastify/TypeScript, réunies dans une image Node Alpine. Aucune modification du moteur Rust. Lecture de PostgreSQL existant, sans RPC Solana, signature, trading, WebSocket, Redis, ni socket Docker. L’interface et toutes les routes API nécessitent une authentification HTTP Basic.

## Démarrer sous Windows / PowerShell

Depuis la racine `D:\dev\solana-copy-trading`, avec les conteneurs existants `db` et `app` déjà démarrés :

```powershell
# Une seule fois : crée dashboard_reader et dashboard/.env, avec mots de passe aléatoires.
# Ne redémarre ni db ni app. Ne modifie pas .env à la racine.
.\dashboard\scripts\setup.ps1

# Vérifie le Compose sans afficher les variables/secrets.
docker compose -f docker-compose.yml -f docker-compose.dashboard.yml config -q

# Construit et démarre UNIQUEMENT dashboard.
docker compose -f docker-compose.yml -f docker-compose.dashboard.yml up -d --build --no-deps dashboard

# L’identifiant du navigateur est observateur. Lire DASHBOARD_PASSWORD localement :
notepad .\dashboard\.env
Start-Process 'http://localhost:8080'

# État et arrêt du seul dashboard.
docker compose -f docker-compose.yml -f docker-compose.dashboard.yml ps dashboard
docker compose -f docker-compose.yml -f docker-compose.dashboard.yml stop dashboard
```

Le rôle existant du moteur et son mot de passe restent inchangés. Le script refuse d’écraser une configuration ou un rôle existants. Si le schéma paper diffère : `setup.ps1 -Schema autre_schema -Role autre_lecteur`. Le schéma doit déjà exister et avoir été initialisé par le moteur. Aucun lancement de migration Rust n’est effectué. La création du rôle et les GRANT sont transactionnels. Le nom de base est lu dans le conteneur `db`, dont les variables doivent correspondre à l’installation existante.

`dashboard/.env` est ignoré par Git et exclu du contexte Docker. Ne pas le partager. Il contient uniquement trois paramètres d’accès au dashboard et le schéma. Il n’est jamais envoyé au navigateur. La configuration n’hérite pas du fichier `.env` du bot. Le mot de passe HTTP Basic est demandé par le navigateur ; le dashboard ne le stocke pas dans localStorage. HTTP est réservé à la boucle locale. Sur une future VM Debian, conserver le bind local, utiliser un tunnel SSH ou un reverse proxy HTTPS avec authentification. Aucun déploiement Proxmox n’est effectué ici.

## Données et comptabilité

Source de vérité : `diagnostics/PAPER_TRADING_V2.md`, `migrations/2026-11-16-120000_paper_trading/up.sql`, `src/paper_trading/{engine,store,runtime}.rs`.

Le compte SQL a USAGE sur le seul schéma paper et SELECT sur **six tables** : `paper_state`, `paper_positions`, `paper_orders`, `paper_sources`, `paper_valuations`, `paper_wallets`. Pas de droits accordés sur les tables historiques d’exécution, paramètres secrets, séquences, inventaires ou mouvements. `default_transaction_read_only=on`, sessions en lecture seule, transactions cohérentes `REPEATABLE READ READ ONLY`, requêtes paramétrées, trois connexions maximum et timeout SQL de cinq secondes. Les privilèges PUBLIC propres à une installation personnalisée doivent aussi être contrôlés par son administrateur ; le test PostgreSQL vérifie l’absence de droits d’écriture sur le schéma et les ordres.

- Capital initial et cash actuel proviennent de `paper_state`. Le nombre de positions ouvertes provient de `paper_positions`.
- Valeur des positions cotables, capital cotable, réalisé, latent cotable, net, BUY/SELL, performances par wallet et drawdown viennent **directement du `summary` du dernier `paper_valuations.document`**. Aucun recalcul de P&L dans le frontend ni dans l’API.
- Cash actuel et dernier mark peuvent différer temporellement. Leurs libellés le signalent ; un avertissement indique si une opération est plus récente que le mark. Les valuations de plus de trois minutes sont marquées obsolètes.
- `reliable=false` empêche d’afficher le P&L net global. Les marks incomplets sont absents des graphiques de capital et de drawdown. Le latent restant est explicitement « cotable ». Un mark complet ancien reste une donnée historique indicative.
- Les graphiques montrent des points réellement persistés, sans interpolation. Les 1 000 derniers marks sont chargés (nombre total visible). L’API permet de paginer/exporter les plus anciens. Les timestamps identiques conservent le dernier mark pour l’affichage, sans modifier les données stockées.
- Le moteur ne persiste pas de valorisation ni de P&L latent **par position**. La table affiche quantité, coût restant incluant frais d’achat et réalisé cumulé. Le graphique de répartition montre le **coût restant**, pas une valeur de marché inventée. Douze positions sont affichées parmi les 200 premières ouvertes, avec le total indiqué. Les positions sont cumulées par wallet/mint ; elles ne constituent pas un historique de lots ou de cycles de clôture.
- Les ordres montrent les montants, prix et frais virtuels persistés ; les ordres non remplis affichent « — » pour les montants exécutés. Les motifs sont des explications des codes du moteur, qui ne persiste pas de message plus détaillé. Solscan pointe vers la **source réelle observée**, jamais vers une transaction paper sur la chaîne. Les quantités et quotes source sont affichées séparément dans leur devise d’origine.
- Les nombres sont transmis comme chaînes décimales, sans calcul comptable JavaScript. `Intl.NumberFormat` sert uniquement à la présentation ; les quantités exactes sont disponibles dans les tooltips/API. Dates en `Europe/Paris`, avec gestion heure d’été/hiver.

Sans ordres ou sans marks, l’interface affiche des états vides ; elle ne crée ni données de démonstration ni courbe initiale artificielle. Le polling attend huit secondes après chaque réponse ; absence de requêtes qui se chevauchent, annulation des lectures sur changement de filtre, conservation du dernier résultat lors d’une erreur API.

## Surveillance et limites de télémétrie

Inspection de PostgreSQL : seules les sources paper et `gap_count` sont persistées. Le dernier swap affiché est le maximum de `paper_sources.document.received_at`. Ce n’est pas le dernier événement Yellowstone global, ni un heartbeat.

`EVENTS_RECEIVED`, `OBSERVED_TRADE`, `NOT_TARGET_OWNER`, `NOT_A_SWAP`, `UNSUPPORTED_PROGRAM`, `UNSUPPORTED_INSTRUCTION`, `DECODE_ERROR` et reconnexions ne sont pas persistés. Ils restent `null` dans l’API et indisponibles dans l’interface. `gap_count` comprend démarrages, coupures et événements invalidant l’inventaire : il ne mesure pas les reconnexions. L’état gRPC reste inconnu ; le statut Docker ne prouve jamais une connexion au flux.

Proposition minimale, non appliquée : une table `paper_telemetry` écrite par Rust par instance de collecteur (UUID et démarrage), avec heartbeat serveur, état déclaré de connexion, dernier événement reçu, dernier trade reconnu, compteurs cumulés par code, reconnexions, dernier slot ; une table de transitions pour début/fin/motif des gaps. Écrire périodiquement et lors des transitions, sans clé privée ni payload sensible ; l’API n’y recevrait que SELECT. L’UUID évite de confondre remise à zéro et baisse de compteurs. Ne pas promettre de backfill ou de continuité pendant un crash.

## API REST

Toutes les routes sont authentifiées et en lecture seule. HEAD est accepté ; POST/PUT/PATCH/DELETE renvoient 405. Pas de CORS ni de proxy de confiance. Erreurs SQL et configuration toujours masquées ; pas de logs de headers ou d’URL PostgreSQL.

| Route | Contenu / paramètres |
| --- | --- |
| `/api/health` | Accessibilité de la table d’état, sans secrets ; ne teste pas Yellowstone |
| `/api/portfolio` | État courant, dernier mark, horodatage de lecture, fraîcheur |
| `/api/positions` | `wallet`, `mint` (partiel), `state=open/closed`, `limit` 1–200, `offset` |
| `/api/operations` | `wallet`, `mint`, `side=BUY/SELL`, `status`, `from/to` ISO 8601, pagination |
| `/api/valuations` | Marks persistés, `from/to` ISO 8601, `limit` 1–2000, `offset`, ordre du plus récent |
| `/api/wallets` | Wallets enregistrés et performance du dernier mark, sinon null |
| `/api/monitoring` | Sources persistées, gaps, signaux absents à null |

Le nombre total et la page sont lus dans une même transaction. Chaque endpoint a sa propre transaction cohérente ; les endpoints d’un polling peuvent chevaucher un commit du worker. L’état JSON/projections V2 et les filtres JSON conviennent au volume actuel ; des index et une rétention seront nécessaires pour un historique massif. Aucun index ni migration n’est ajouté au moteur par cette livraison.

## Vérification et développement

Node 22.12+ et npm (versions requises par [Vite](https://vite.dev/guide/)). Configuration du serveur selon la [référence Fastify](https://fastify.dev/docs/latest/Reference/Server/). Dépendances verrouillées dans `package-lock.json`.

```powershell
cd dashboard
npm ci
npm test
npm run build
npm audit
```

Le test PostgreSQL est explicitement ignoré sans `DASHBOARD_TEST_DATABASE_URL`. Pour l’exécuter sans ouvrir de port PostgreSQL et sans transférer de secret au navigateur :

```powershell
# Depuis la racine du dépôt. Image de test distincte, sans effet sur le bot.
docker build --target build -t solana-dashboard-test .\dashboard
docker run --rm --network solana-copy-trading_default --env-file .\dashboard\.env solana-dashboard-test node --import tsx --input-type=module -e 'process.env.DASHBOARD_TEST_DATABASE_URL=process.env.DASHBOARD_DATABASE_URL; await import("./tests/postgres.test.ts")'
```

Adapter le nom de réseau si le projet Compose a été renommé. Le test ne crée aucun ordre ni mark dans la base live. Il compare les chiffres avec les documents PostgreSQL, teste les filtres, les sept routes, les champs inconnus et les privilèges SELECT. Les tests unitaires vérifient authentification, refus des mutations, validation des filtres, limites de pagination et masquage des erreurs. La construction de l’image exécute tests et builds ; l’image finale ne contient ni tests ni dépendances de développement. Le conteneur tourne en utilisateur `node`, système de fichiers en lecture seule, sans capabilities, avec healthcheck authentifié.

Pour développer l’UI : démarrer l’API avec ses seules variables dashboard chargées côté serveur (`npm start` après build), puis `npm run dev` (Vite relaie `/api` vers 127.0.0.1:8080). Ne pas partager le serveur Vite sur Internet ; l’authentification de production couvre l’ensemble des fichiers statiques.

Les résultats réellement exécutés sur cette livraison sont consignés dans `VERIFICATION.md`.
