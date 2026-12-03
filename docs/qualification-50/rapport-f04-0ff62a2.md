# PR #50, candidat expérimental `0ff62a2` : démarrage et F04

**Verdict : F04 FAIL** (3 reprises au premier PLAY, échec au cycle 4 ; critère : 5 sur 5). Cycle 5 non exécuté.

## Candidat

- Source : `0ff62a2f1839ef517d8bffba7cac3499c4366341`, branche `qual/50-classic-sliding-origin` (portage classique).
- Application préparée : `9527cc74b3decbacd267654aeb0aa0a2e4986463218b4a99c07e6441067307fa`, 1 282 432 octets, `0x50000`.
  Options : `usb-debug,board-devkitc-1`, sans les options par défaut.
- Contrôles locaux : 222/222 tests, formatage, clippy, contrôles JS, 7 compilations ESP32-S3. Aucune CI GitHub.
  Outils locaux différents de la CI (Rust ESP 1.97.0 contre 1.98.1.0, espflash 4.7.0 contre 4.6.0).
- Banc : `board_1`, Metronic 477144, station Adroit Jazz Underground (dernière sélection relevée ; API non consultée
  pendant cette qualification, la console montre la connexion à son serveur au démarrage).

## Résultats

| Étape | Observation opérateur | Résultat |
|---|---|---|
| Démarrage sans intervention | « le son est revenu seul ! » | PASS ; stabilité de 30 s : voir limites |
| F04 cycle 1 | « c'est ok, son parfait ! » | PASS |
| F04 cycle 2 | « le son est ok ! » | PASS |
| F04 cycle 3 | « ok » | PASS |
| F04 cycle 4 | « ca n'a pas fonctionner ! pas de son » | **FAIL** ; arrêt, aucun second PLAY demandé |
| F04 cycle 5 | | NON EXÉCUTÉ |

F01, F02, F03, F05, F06, F07 : non exécutés sur ce candidat.

## Traces

- Démarrage (historique non horodaté) : un premier essai TLS échoue (horloge non synchronisée), le second réussit ;
  session ouverte, `consumer inactive`, puis `REBASE on read of sector 0`, puis lecture qui progresse.
- Cycles 1 à 4 : chaque reprise montre `REBASE on explicit head retry`. **Aucun `REBASE on read of sector 0` dans
  les extraits F04.**
- Cycles 1 à 3 : la lecture progresse ensuite près du direct (relevés après les cycles 1, 2 et 3).
- Cycle 4 (heures de réception, UTC) : `consumer inactive` 17:49:53 ; REBASE 17:51:00 ; `consumer inactive`
  17:51:02 ; position consommée figée à 26493696 aux relevés de 17:51:39 et 17:52:56 alors que le flux avance.
- Même signature visible que l'échec F04 du candidat `8434f59` (REBASE explicite, puis `consumer inactive`
  environ 3 s après, selon les heures rapportées dans la campagne ; journal brut non conservé).
- Aucun `WARN`, `ERROR` ni plantage dans les extraits ; aucune perte ni coupure de capture signalée.

## Ce qui n'est pas établi

- La cause de l'échec. Le volume lu après la réouverture et les octets reçus par le lecteur ne sont pas tracés
  (`msc-trace` absent). Le retour en mode protégé n'a pas de message.
- Une amélioration par rapport à `8434f59` (échec au cycle 1, un seul essai) ou à #49 : trop peu de cycles.
- Un effet du format VBR.

## Limites de preuve et écarts

- **Livraison non vérifiée sur journal** : le dossier temporaire est devenu indisponible pendant la livraison ; le
  journal d'écriture et de relecture n'a pas été lu. Le script n'appelle le redémarrage qu'après relecture conforme,
  et le son est revenu : indice, pas preuve. L'empreinte installée n'a pas été relue.
- La première tâche de capture a été arrêtée de force ; une seconde session, sans redémarrage ni flash, a été
  autorisée et ouverte.
- Stabilité de 30 s au démarrage : non déclarée explicitement ; l'opérateur a répondu « stop » à une consigne
  conditionnée à cette stabilité. Cycles 3 : réponse « ok » à la question « son revenu et stable ».
- Les heures sont celles de réception par le poste hôte ; certaines lignes arrivent groupées avec jusqu'à environ
  une minute de retard. L'heure exacte des appuis n'est pas connue.
- Les journaux bruts de F01, de la préparation F02 et du premier F04 sur `8434f59` ont été perdus avec l'ancien
  dossier. `evidence/00-historique-uart.sanitized.log` (historique conservé par IDLab, non horodaté, complétude non
  garantie) contient des démarrages antérieurs ; il n'a pas été réattribué scénario par scénario. Aucun essai n'a été
  rejoué pour compenser.
- Le jeton IDLab collé dans la conversation a été réutilisé pour cette session ; son fichier a été supprimé à la
  lecture. Une copie peut subsister dans l'ancien dossier temporaire : **le jeton est à révoquer**.

## État laissé

Contrôle IDLab libéré. Aucun redémarrage, flash, changement de configuration ou modification du code pendant la
session F04. Aucune fusion, aucune issue clôturée.
