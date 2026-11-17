# Vérifications — 16 novembre 2026

## Résultat exécuté

Le service `dashboard` est démarré et healthy sur `127.0.0.1:8080`. PostgreSQL reste sans port publié. Le bot (`d464f9ebc959`) et PostgreSQL (`f82ef1aa5340`) ont conservé leurs identifiants de conteneur depuis l’inspection initiale : aucun redémarrage de ces deux services. Aucun fichier Rust ou migration existante n’a été modifié par cette livraison ; les modifications préexistantes de la copie de travail sont conservées.

La base réelle consultée est `copytrade`, schéma `paper_v2`. À la vérification finale, le portefeuille avait un cash et un capital initial de **1 000 USDC**, zéro position ouverte et zéro opération. L’API a renvoyé le mark **245**, enregistré à **14:47:12 Europe/Paris**, avec `stale=false`. L’historique renvoyait les identifiants numériques `245, 244, 243`. Ces chiffres sont un constat horodaté ; le worker continue à enregistrer ses marks.

## Tests et builds

- `npm test` : **5 tests API/sécurité réussis**, un test PostgreSQL explicitement ignoré sans configuration de base.
- Test PostgreSQL exécuté séparément dans l’image de build, sur le réseau Compose et avec le rôle `dashboard_reader` : **1 test d’intégration réussi**, aucune écriture de données paper.
- Le test d’intégration vérifie les montants exacts et le summary persisté, les filtres SQL paramétrés, les dates avec millisecondes, les positions clôturées, les sept endpoints, les signaux monitoring absents à `null`, le mode SQL read-only et l’absence de droits INSERT/UPDATE/DELETE/CREATE.
- Régression vérifiée : le dernier mark et les pages d’historique utilisent le tri numérique du champ PostgreSQL qualifié `v.id`. La conversion `id::text` est réservée à la sérialisation et ne doit pas imposer un tri lexicographique (`99` avant `245`).
- Les tests API couvrent l’authentification des sept routes et des fichiers statiques, le refus des mutations, les limites de pagination, les filtres invalides, les erreurs sans secrets, les URL inconnues et l’impossibilité de servir `.env` ou de traverser le répertoire statique.
- `npm run build` : TypeScript strict, Vite frontend et compilation du serveur réussis. Bundle JS environ **297 kB**, **100 kB gzip** ; CSS environ **10 kB**, **3,2 kB gzip**.
- Build Docker multi-stage de production réussi, avec tests et build exécutés dans le stage de construction. Image de production environ **195 MB non compressés**, utilisateur `node`, sans dépendances de développement.
- `docker compose -f docker-compose.yml -f docker-compose.dashboard.yml config -q` : réussi.
- Audit final de toutes les dépendances : **0 vulnérabilité npm signalée**. `@fastify/static` a été mis à niveau vers une version corrigée ; le lockfile est livré.
- Revue React : effets avec annulation et nettoyage du timer, polling sans chevauchement normal, chargement des endpoints en parallèle, destruction/redimensionnement des graphiques, clés wallet/mint et event_key stables, filtres étiquetés et navigation clavier.

## Contrôles HTTP réels

Page `/` et les sept endpoints : HTTP **200** avec authentification. Le contrôle PowerShell a également traversé le port hôte `127.0.0.1:8080`. Sans authentification : **401**. POST `/api/operations` : **405**. `/.env` : **404**. Le healthcheck authentifié du conteneur réussit.

Le conteneur final a été inspecté : utilisateur `node`, rootfs en lecture seule, toutes les capabilities supprimées, aucun montage, bind exclusivement sur `127.0.0.1`. Les fichiers `.env`, `node_modules` et `dist` sont ignorés par Git ; `.env` est exclu du contexte de build et n’est pas incorporé à l’image.

## Limites de validation et des données

La vérification visuelle automatisée n’a pas été réalisée : le navigateur intégré a refusé la navigation protégée par HTTP Basic (`ERR_INVALID_AUTH_CREDENTIALS`). Aucun contournement ni désactivation de l’authentification n’a été ajouté. Ouvrir `http://localhost:8080` dans le navigateur habituel et saisir `observateur` avec `DASHBOARD_PASSWORD` lu localement dans `dashboard/.env`. Les builds, la réponse HTML et les API sont vérifiés ; le rendu final ordinateur/téléphone et les interactions graphiques restent à contrôler manuellement.

La base live étant sans opérations ni positions, les lignes de trades remplis, rejets et positions non cotables n’ont pas fait l’objet d’une vérification visuelle sur des données live. Aucun exemple de trade n’a été injecté pour remplir artificiellement les tableaux. Les marks existants vérifient réellement la lecture de l’historique.

Les compteurs du décodeur, le dernier événement global et les reconnexions ne sont pas persistés ; ils sont affichés indisponibles. L’état gRPC reste inconnu. Seuls les swaps reconnus et persistés et le compteur de gaps peuvent être lus. La proposition minimale de télémétrie figure dans README et n’a pas été appliquée au Rust.

Les valorisations individuelles de positions ne sont pas persistées. Le coût restant est disponible, le latent individuel reste indisponible ; la répartition est libellée par coût. Les KPI P&L et drawdown réutilisent le summary du moteur. L’historique affiché est limité aux 1 000 derniers marks, avec pagination API disponible, et la répartition affiche douze positions au maximum avec son périmètre indiqué.

Aucun déploiement Proxmox ni ouverture réseau publique n’a été effectué.
