# Campagne X3 — candidat historique `7ec47f4` sur board_1 — bilan comparatif CBR / VBR

2026-12-02, heures UTC. Preuves : `campagne/` (un dossier par essai), `livraison/`, `preparation/`.

## Cadre

- Carte `board_1` (ESP32-S3, MAC `9c:13:9e:ac:4e:8c`), application `f0c52667…` (`7ec47f4` nominal, sans journal des READ(10)),
  livrée le même jour à 11:14 (livraison PASS, `livraison/livraison-2/`).
- Lecteur : Metronic, gestes et écoute par l'opérateur. Redémarrages : `console.reset` IDLab (Metronic alimenté).
- Flux : station 1 « Mon petit France Inter » (CBR 128 kbit/s, HTTP) ; station 3 « Adroit Jazz Underground » (VBR ~264 kbit/s
  mesurés, HTTPS).
- Critère principal : son au premier PLAY. Après un redémarrage, le retour spontané du son (sans PLAY) est compté PASS.
- Aucun flash, aucune modification de code, aucune instrumentation pendant la campagne.

## Résultats nominaux

| Essai | CBR 128 kbit/s | Adroit VBR |
|---|---|---|
| 15 min de lecture continue | PASS (16,0 ko/s, avance 80,3–80,6 ko, aucune coupure) | PASS (33,0 ko/s, avance 71,6–80,9 ko, aucune coupure) |
| Redémarrages, son revenu seul | **3/3** | **2/3** (n°1 FAIL : ni retour spontané ni son au premier PLAY) |
| STOP 60 s / PLAY, son au premier PLAY | **5/5** | **3/5** (cycles 3 et 5 FAIL) |
| PAUSE 120 s / PLAY | PASS | PASS |
| **Total des reprises (redémarrages + STOP + PAUSE)** | **9/9** | **6/9** |

Console sur toute la campagne : aucun `WARN`/`ERROR`, aucune perte d'octets UART. Santé API (flux, USB, Wi-Fi) prête à chaque
échec.

## Tentatives de récupération (hors verdict)

| Après | Récupération | CBR intermédiaire | Retour Adroit |
|---|---|---|---|
| Redémarrage 1 FAIL (12:12) | X2(a) variante A n°1, 12:15–12:16 | son seul, ~4 s | son seul, ~3 s |
| Cycle 3 FAIL (12:24) | X2(a) variante A n°2, 12:26 | son seul, ~5 s | son seul, ~4 s |
| Cycle 5 FAIL (13:21) | X2(a) variante A n°3, 13:24 | son seul, ~6 s | son seul, ~3 s |

**3/3** : station 3 → 1 → 3 par l'API, sans PLAY. Avec un changement intermédiaire de contenu, ce n'est pas un test
isolé de réénumération USB.

Le PLAY unique prévu par le critère, après le redémarrage 1, n'a pas récupéré : brève relecture, puis nouvel abandon.

## Écarts et incidents

- **Cycle 5, première tentative annulée :** PLAY appuyé par erreur ~18 s après le STOP. Le son est revenu ; tentative
  hors comptage, cycle refait.
- **Pause opérateur :** ~40 min de lecture Adroit continue, 12:28–13:09, sans anomalie. Ce n'est pas un essai de la
  recette.
- **Banc :** à 11:36, une requête IDLab est restée bloquée ~60 s à l'arrêt de la capture, sans perte de données.
- **Démarrage :** Wi-Fi lent (12–15 s) à deux redémarrages. Échec TLS « horloge non synchronisée » systématique au
  premier essai Adroit après un redémarrage, réussi au second (~3 s). Sans lien constaté avec les échecs : le
  redémarrage 2, réussi, a eu les deux.

## Ce que montrent les traces (sans attribution de cause)

- **Signature commune des 3 échecs Adroit :**
  - le Metronic ouvre ou reprend la lecture ;
  - la carte recale (`REBASE on read of sector 0` aux cycles 3 et 5 ; `explicit head retry` au PLAY après le redémarrage 1) ;
  - le Metronic lit 2 à 3 s, puis abandonne et n'envoie plus aucune commande, carte saine.
- **Le même chemin réussit ailleurs :**
  - en CBR, chaque PLAY après STOP passe aussi par `REBASE on read of sector 0`, 5 fois sur 5 ;
  - sur Adroit, les cycles 1, 2 et 4 aussi.
  - Le recalage seul ne distingue donc pas succès et échec.
- **PAUSE :** reprise sans recalage, à l'offset mémorisé, réussie sur les deux flux.
- **Représentation par changement de station :** 4/4 sur Adroit, ouverture initiale de 11:54 comprise. La représentation
  par redémarrage n'a réussi que 2 fois sur 3.
- L'image nominale ne journalise pas les READ(10). Ce qui sépare un PLAY réussi d'un PLAY abandonné sur Adroit n'est pas
  observable ici. C'est le rôle de l'image instrumentée `5d5e390`, ou de X0 pour la part liée au contenu.

## Lecture

- **Référence matérielle de `7ec47f4` :**
  - CBR 128 kbit/s : 9/9 reprises.
  - Adroit VBR : 6/9 reprises, avec 2 échecs sur 5 en STOP/PLAY et 1 sur 3 en redémarrage.
  - Lecture continue sans défaut sur les deux flux.
- L'écart CBR/VBR est net sur l'ensemble (9/9 contre 6/9), mais les effectifs restent petits. Il ne désigne pas une cause :
  - le débit, le format VBR, le contenu du début de flux (réservoir, absence de trame `main_data_begin == 0`) et HTTPS
    varient ensemble entre les deux stations ;
  - X0, le contenu Adroit sur une vraie clé, est l'expérience prévue pour séparer la part du contenu.
- La campagne ne reproduit ni ne réfute les 23/23 ouvertures et 25/25 premières reprises de #47. Celles-ci portaient sur le
  CBR, résultat retrouvé ici.

## Clôture

- Station initiale (3, Adroit) sélectionnée à la fin ; LED 36 ; santé prête. Contrôle IDLab libéré à 13:28:57.
- Fichier local du jeton supprimé ; le jeton est à révoquer.
- Preuves : un dossier par essai (`uart.log`, `events.log`, `history-before.log`, instantanés à l'échec, `observations.txt`
  pour X2(a)), sorties `campaign-*.out`, script `capture.py`.
