# Solana Copy Trading — prototype d'observation

Ce dépôt contient à l'origine un bot d'exécution Pump.fun. Le démarrage de ce prototype a été isolé en **observation seule** : il écoute les transactions des wallets configurés et journalise les swaps décodés, sans charger de clé, construire/signer de transaction, appeler un RPC de simulation ni envoyer une transaction.

Le périmètre actuel est limité aux instructions Pump.fun reconnues par le décodeur existant. Ce n'est pas un produit de trading, une simulation de portefeuille ou une promesse de performance.

## Diagnostic de l'architecture existante

- `GeyserStream` et `TransactionDecoder` réutilisent le flux Yellowstone et le décodeur Pump.fun pertinents.
- Avant ce prototype, `main` initialisait une clé, Helius, 0slot, le cache de positions et des flux de frais, puis le service de copie construisait et signait des transactions. `SIMULATE_MODE` était une simulation RPC d'une transaction signée, pas du paper trading.
- Le chemin de soumission réel a été désactivé et le service de copie ne construit plus de transaction. Le binaire refuse également de démarrer si `OBSERVE_ONLY` vaut `false`.
- PostgreSQL reste disponible avec authentification pour les phases ultérieures, mais l'observation courante n'en dépend pas et n'écrit pas en base.
- Le déploiement Docker précédent utilisait l'authentification PostgreSQL `trust`, publiait son port, et ajoutait des privilèges de débogage non nécessaires. Ces réglages ont été supprimés.

Les autres modules (construction d'instructions, positions, dépôts et simulation RPC) sont conservés comme composants historiques, mais ne sont pas utilisés par le démarrage observation. Ne les réactivez pas pour cette étape.

## Windows 11, Docker Desktop et WSL2

Installer Docker Desktop avec le backend WSL2 activé, puis lancer ces commandes depuis PowerShell à la racine du dépôt :

```powershell
Copy-Item .env.example .env
notepad .env
```

Dans `.env` :

1. Remplacer `POSTGRES_PASSWORD` par un mot de passe local fort (caractères URL-safe recommandés; encoder les caractères réservés dans une URL).
2. Remplacer `FOLLOW_WALLETS` par une ou plusieurs adresses **publiques** Solana valides, séparées par des virgules.
3. Garder `OBSERVE_ONLY=true`.
4. Pour PublicNode, obtenir un jeton personnel seulement après vérification des prix/quotas, puis le saisir dans `GRPC_X_TOKEN`. Pour un autre endpoint, suivre ses exigences d'authentification.

Valider la configuration puis démarrer :

```powershell
docker compose config -q
docker compose up --build -d
docker compose ps
docker compose logs -f app
```

Arrêter :

```powershell
docker compose down
```

Le service PostgreSQL n'a aucun port publié sur l'hôte; seul le réseau Compose peut y accéder. Ses données résident dans le volume nommé `postgres-data`. L'observateur ne dépend pas de la disponibilité de PostgreSQL. Aucun port HTTP de l'application n'est ouvert. Aucun privilège Linux supplémentaire n'est accordé. Les volumes nommés pour `target` et le registre Cargo évitent les problèmes de performances et de permissions fréquents avec les répertoires Windows montés.

L'observation seule ne nécessite ni migration ni connexion PostgreSQL. Aucun `WALLET_PRIVATE_KEY`, compte Helius ou compte 0slot n'est requis.

## Yellowstone gRPC et fournisseurs

Le dépôt réutilise le client Yellowstone existant. Le client accepte un jeton optionnel via l'en-tête Yellowstone `x-token` (`GRPC_X_TOKEN`), mécanisme fourni par `yellowstone-grpc-client` 9.0.0.

PublicNode annonce un service Yellowstone/GRPC. Un test gRPC sur `solana-yellowstone-grpc.publicnode.com:443` a atteint le service, qui a répondu `PermissionDenied: ... requires a personal token`. Le handshake réseau fonctionne, mais l'abonnement authentifié et l'accès sans frais ne sont pas vérifiés. La page indiquée par le service pour obtenir un jeton est <https://www.allnodes.com/publicnode>; vérifier les prix et quotas actuels avant toute inscription ou utilisation.

Pour une alternative sans abonnement API, l'application accepte n'importe quel endpoint Yellowstone compatible dans `GRPC_ENDPOINT` ainsi que son `x-token` optionnel. Aucun autre endpoint public gratuit n'a été validé dans cet audit. Un nœud Solana auto-hébergé avec plugin Geyser évite une facture de fournisseur, mais demande du matériel, de la bande passante et de la maintenance. Ne fournissez pas de jeton ou de service payant sans en vérifier les coûts et quotas.

## Paper trading — étape distincte, non implémentée

La simulation RPC historique valide l'exécution d'une transaction construite; elle ne simule ni portefeuille ni performance, et n'est pas appelée par ce prototype. La phase paper trading devra être ajoutée comme moteur indépendant, sans appel de soumission ni clé :

- portefeuille virtuel et registre d'événements immuable, initialisés avec un solde virtuel explicite;
- règles explicites de conversion taille cible → quantité, prix exécuté estimé et politique sur les transactions manquées;
- slippage configurable appliqué au prix observé, frais réseau/protocole estimés et inscrits séparément;
- inventaire par mint, valorisation réalisée/non réalisée, cash restant et P&L calculé depuis le registre;
- tests déterministes sur prix, frais, slippage, achats, ventes partielles et cas d'erreur, sans confondre résultats estimés et transactions on-chain.

Aucun portefeuille virtuel, prix futur, frais futurs ou P&L n'est simulé dans la présente étape.

## Tests et limites de vérification

La suite comprend des tests unitaires pour le verrouillage en observation et le refus de soumission réelle, ainsi qu'un test d'intégration vérifiant que le binaire refuse un démarrage avec `OBSERVE_ONLY=false`. Vérifications exécutées dans Docker Desktop/WSL2 : compilation durant `cargo test`, tests réussis, configuration Compose valide et test d'authentification PostgreSQL réussi. Exécuter avec le toolchain Rust installé :

```powershell
cargo test --locked
cargo clippy --lib --bin copy-trade --tests --all-features -- -D warnings
cargo fmt --all -- --check
```

`cargo clippy --all-targets` signale aussi deux problèmes préexistants `uninlined_format_args` dans `benches/decode.rs`; le banc n'est pas modifié par ce prototype. Le handshake gRPC PublicNode a été testé sans jeton et le service a explicitement refusé l'accès en exigeant un jeton personnel. L'abonnement avec jeton n'a pas été vérifié, aucun jeton n'ayant été fourni. Un statut HTTP/TLS n'est pas une validation de l'abonnement Yellowstone. Aucun résultat de performance ou de rentabilité n'est revendiqué.

## Licence

MIT
