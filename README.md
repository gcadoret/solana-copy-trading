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

## Diagnostic des déconnexions Yellowstone

L'erreur observée (`INTERNAL`, HTTP/2 `PROTOCOL_ERROR`, reset par le pair) établit que le flux a été réinitialisé à distance; elle n'établit pas pourquoi. L'intervalle de PING client à 20 s était une hypothèse plausible, car les [recommandations gRPC keepalive](https://grpc.io/docs/guides/keepalive/) déconseillent les intervalles inférieurs à une minute et les serveurs peuvent imposer un intervalle minimal. Il est passé à 5 min, avec les PING hors flux désactivés. Cette modification est plus conservative, mais sa capacité à corriger le reset PublicNode reste à confirmer avec un jeton valide.

Le `main` courant ne lance qu'une souscription TARGET. Les méthodes SELF et blocks-meta ne sont pas démarrées; aucune concurrence entre plusieurs souscriptions n'explique donc à elle seule ce cas d'exécution. Les quotas PublicNode n'ont pas été vérifiés. Éviter d'activer d'autres souscriptions avant de connaître les limites du fournisseur.

Les erreurs d'item gRPC et la fermeture du flux terminent maintenant la session concernée. La reconnexion applique un délai exponentiel avec jitter (environ 0,5–1 s au premier essai, plafond 60 s), remis au début après une connexion stable de 5 min. Les signatures récentes sont dédoublonnées en mémoire dans une fenêtre bornée à 10 000 entrées; ce n'est pas une déduplication persistante.

## Décodage des ventes Pump.fun V2

Le filtre Yellowstone `account_include` peut recevoir une transaction si un wallet suivi figure dans ses clés globales. L'attribution vérifie désormais exclusivement le champ **`user` de l'instruction de swap**, selon le programme et le discriminateur de l'IDL officielle, y compris en CPI. Un autre compte de l'instruction ou le fee payer ne suffit pas.

Le [diagnostic vérifiable](diagnostics/README.md) détaille les 12 dernières signatures des logs, les captures RPC, les variantes Pump.fun/PumpSwap et les recommandations de wallets. Le rejeu déterministe de `4bpRNnH6...DM1L6SjF` reconnaît un SELL de `C5TUkUFKEJnR6XGVgw7dbGrVBEqJMPjk4WfQkg6zC18f`, jamais de cupsey. Utilisateur, mint et sens de l'événement sont recoupés avec l'instruction; les événements CPI et les logs émis par Pump sont pris en charge.

Chaque événement reçu est classifié; les rejets détaillés sont au niveau DEBUG, avec un résumé cumulé INFO toutes les 60 secondes, même sans trafic et pendant les reconnexions. Activer `RUST_LOG=info,copy_trade::modules::decoder=debug,yellowstone_grpc_client=info` dans `.env`, puis relancer le processus pour utiliser le nouveau code. Garder `OBSERVE_ONLY=true`. Les variantes identifiées mais non décodées sont explicites; les quotes non-SOL ne sont pas interprétées comme des SOL.

Rejeu hors réseau : `cargo run --locked --offline --example diagnose_transactions`. Tests : `cargo test --locked --offline`. Aucune clé ou connexion gRPC n'est nécessaire pour ce rejeu.

## V2 � paper trading strictement virtuel

Le module ind�pendant `paper_trading` consomme d�sormais les �v�nements attribu�s aux wallets suivis. Il persiste sources, ordres, positions et mouvements dans PostgreSQL/Diesel, applique une latence, un slippage et un mod�le de frais explicites, et rejette les prix impossibles. `OBSERVE_ONLY=true` reste obligatoire : aucun ancien module d'ex�cution n'est r�activ�.

Voir le [guide V2](diagnostics/PAPER_TRADING_V2.md) pour la configuration, la migration d�di�e, les limites des prix publics et de l'inventaire du trader, les commandes Docker, la CLI et les tests ex�cut�s. Le moteur est activ� par `PAPER_TRADING_ENABLED=true`; sans ce param�tre l'observateur fonctionne sans PostgreSQL.

```powershell
docker compose exec app cargo run --locked --bin copy-trade -- paper wallet
docker compose exec app cargo run --locked --bin copy-trade -- paper operations
docker compose exec app cargo run --locked --offline --example paper_replay
```

Le rejeu utilise une capture r�elle de cupsey et des prix synth�tiques ind�pendants explicitement �tiquet�s : c'est une validation comptable, pas une mesure de rentabilit� historique. Les ventes sans inventaire source fiable sont `SKIPPED_UNKNOWN_INVENTORY`; les ordres sans prix exploitable sont `SKIPPED_UNPRICED`.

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
