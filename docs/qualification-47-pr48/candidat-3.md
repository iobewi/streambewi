# Candidat matériel 3

**État : image instrumentée livrée et campagne exécutée (résultats en fin de document) ; firmware nominal non livré.** Les dossiers des candidats
[1](README.md) et [2](candidat-2.md) sont conservés sans changement.

## Identité

Logiciel audité : `ac5ab8a6b36d4cd143e866436b8096bb8206aa45` (PR #48, CI réussie : run 46282122950).

| | Instrumentée | Nominale |
|---|---|---|
| Branche | `qual/47-pr48-classic-trace` | `qual/47-pr48-classic` |
| SHA source | `5d5e390676a4363ab6959885d621bd9422c42657` | `7ec47f44b332df2f2d272f63ea0d95458e19ce5a` |
| Features | `usb-debug,msc-trace,board-devkitc-1` | `board-devkitc-1` |
| Application à `0x50000` (octets) | 1 281 088 | 1 241 632 |
| SHA-256 de l'application | `005b2a99141c4b7e1506b8ed10f017e012f084c3676cf2afcaa745d899c1ed26` | `f0c52667833c013b021ec2021a1f03104d841ee7df35ad2de933a38fa0ca77ec` |
| SHA-256 de l'image complète (non écrite) | `e98ec8f583334218d8c3a8134e76067852fac8cea92a6bb0f4e70ac510748745` | `bd87d50ac6fdc97c3858396f36de5a9c35b8a1217f8e76c0e7991fab69d2ab25` |
| Dernier octet écrit | `0x188C3F` | `0x17F21F` |
| Fin d'effacement (secteurs de 4 Kio) | `0x189000` (313 secteurs) | `0x180000` (304 secteurs) |
| Libre dans la partition application | 290 816 | 327 680 |

Outils : rustc esp 1.97.0-nightly (8ea53bcd7), xtensa-esp-elf-gcc 16.1.0, espflash 4.7.0 (la CI utilise 4.6.0).
Bootloader, table et octets jusqu'à `0x50000` identiques à ceux de l'image du candidat 2 ; la zone de
configuration y vaut `0xFF`, l'image complète ne doit donc pas être écrite.

## Dépendances

`Cargo.lock` identique sur les deux branches, SHA-256
`24b1897ff50e440d574f286510aaec868978f3663bb944f1a8f922f86ae0e107`.

- 32 crates `rust-mcu-libs` à `876d1404d2bdb70dfdc68684867fea70a3e87620` (Wi-Fi #113 qualifié) ;
- `iobewi-rolling-stream` et `iobewi-mp3-framer` à `3e6c8b6ea587b27c51da0ee576a812b11dac2f23` ;
- aucun crate en double. `3e6c8b6` descend de `876d140` ; entre les deux, seuls ces deux composants et la liste
  des membres du workspace changent.

La PR utilise `f9a2a9a` pour les autres crates : la CI et la revue ne couvrent pas cette composition.

## Différences avec le logiciel audité

- Portage : les 7 commits `0e759b7..ac5ab8a`, après le candidat 2. Lignes modifiées de `app/src` et `docs`
  identiques à la PR (comparaison triée, 637 lignes).
- Manifestes : `RollingStream` déclaré dans `core/Cargo.toml`, framer dans `app/Cargo.toml`.
- Adaptation (`7ec47f4`) : `record_frame` et `clear_origins` rendus `pub`, la politique de flux étant ici le crate
  `streambewi-core`. Aucun changement de comportement.
- `stream.rs` et `usb.rs`, hors tests : seuls des chemins d'import et un commentaire diffèrent de la PR.
- Héritées de la base classique : partitionnement sans OTA, absence du mode maintenance (`status.rs`, `setup.rs`,
  `main.rs`, `ota.rs`), scripts et cibles associés.
- Branche instrumentée : ajoute `msc_trace.rs`, inchangé depuis le candidat 2, et son raccordement.

## Qualification logicielle du portage

| | Tests sur PC | Clippy, rustfmt |
|---|---|---|
| PR à `ac5ab8a` (relancée ici) | 214 réussis | CI réussie |
| Nominale | 172 + 11 + 1 + 24 = 208 réussis | conformes |
| Instrumentée (`--features streambewi/msc-trace`) | 180 + 11 + 1 + 24 = 216 réussis | conformes |

7 tests de la PR sont absents du portage ; tous concernent la maintenance, l'OTA ou le partitionnement OTA (la
base classique a son propre test de partitionnement). Compilation ESP32-S3 release réussie pour les deux
variantes, avec l'avertissement d'éditeur de liens « LOAD segment with RWX permissions ».

## Mémoire statique (écart avec le candidat 2, identique pour les deux variantes)

| | Instrumentée | Nominale |
|---|---|---|
| `.data` | 114 684 (+1 184) | 113 532 (+1 184) |
| `.bss` | 142 944 (+1 464) | 136 064 (+1 464) |
| Réserve de pile à l'édition des liens | 39 936 (−2 648) | 48 496 (−2 648) |
| Marge au-dessus du seuil produit de 16 384 | 23 552 | 32 112 |
| Bloc des tâches produit | 21 104 (+1 464) | 21 016 (+1 464) |
| `.text` | 926 759 (+4 700) | 900 671 (+4 696) |

- +1 464 : bloc des tâches, où vit la tâche de flux avec le framer (tampon de 1 445 octets).
- +1 184 : données statiques, dont l'index des frontières (128 positions de 8 octets et 128 indicateurs).
- Tas inchangé (80 Kio, plus 73 744 octets de RAM récupérée) ; aucune nouvelle allocation dynamique repérée hors
  tests.
- **L'usage maximal réel de la pile n'est pas mesuré.** La réserve respecte le seuil, ce qui ne garantit pas la
  marge à l'exécution, notamment pendant HTTPS. La variante instrumentée a la plus petite réserve.

## Banc et flux

- `board_1`, ESP32-S3 N16, MAC attendue lors des livraisons précédentes ; identité à reconfirmer avant écriture.
  Aucun accès au banc pendant la préparation.
- Station 1 (initiale), « Mon petit France Inter », HTTP :
  `http://icecast.radiofrance.fr/monpetitfranceinter-midfi.mp3`.
- Station 2, « France Inter La musique d'Inter », HTTPS :
  `https://icecast.radiofrance.fr/franceinterlamusiqueinter-midfi.mp3`.
- Les deux, sur un extrait de 64 Kio lu le 2026-11-29 hors carte : MPEG-1 Layer III, 128 kbit/s, 48 kHz,
  joint stereo.

## Plan d'écriture (soumis à autorisation)

Application instrumentée seule, en un bloc à `0x50000`. Application attendue avant écriture : candidat 2,
`eb9f93991449e21f3ee34241fc78857501d871e465e5667ea7c6a12fe8479103` ; en cas d'écart, aucune écriture.
Relectures : application ; bootloader et table (`0x0`–`0x9000`) et configuration (`0x9000`–`0x49000`) avant et
après. Un seul reset. Aucun effacement global.

Retour arrière, sur autorisation distincte : application nominale Wi-Fi #113 `2a80a339…` (1 232 800 octets), ou
candidat 2 `eb9f9399…` (non accepté par l'opérateur).

## Livraison de l'image instrumentée

Livraison autorisée par l'opérateur. Une première tentative a échoué à l'ouverture de session
(`404 device_disconnected`), avant toute action. Seconde tentative : MAC conforme ; application précédente
`eb9f9399…` vérifiée ; plan IDLab limité à une image (`0x50000`, 1 281 088 octets, empreinte autorisée) ; écriture
en un bloc ; relecture `005b2a99…ed26` identique ; `0x0`–`0x9000` inchangés ; configuration identique avant et
après (`df1fd061…`) ; un seul reset. Le plan IDLab n'affiche pas les plages effacées : la limite d'effacement
découle de l'adresse et de la taille, elle n'a pas été observée directement. L'empreinte de configuration diffère
de celle des livraisons précédentes (`d716e9ed…`) ; des changements de station avaient été enregistrés entre-temps
(contenu non comparé).

## Résultats (image instrumentée)

Les durées sont les silences de READ(10) mesurés dans la trace. Le son et la LED physique sont ceux rapportés par
l'opérateur. Le nombre d'appuis PLAY est celui déclaré par l'opérateur ; la trace compte des ouvertures, pas des
appuis.

| ID | Observation technique | Opérateur | Verdict |
|---|---|---|---|
| Q47-01 HTTP 15 min | 903 s ; 15 998 o/s ; avance 79 104–80 768 o ; silence max 274 ms | sans anomalie ; LED verte fixe | PASS |
| Q47-02 PAUSE 5/10/15 s | 6,5 / 11,5 / 16,6 s ; drain 123 648 / 177 024 / 265 344 o ; LBA suivante ; ≥31 s de lecture après chaque | 1er PLAY, stable, LED verte fixe | PASS |
| Q47-03 PAUSE 20/25/60 s | 21,6 / 25,2 / 60,5 s ; drain 340 992 / 396 288 / 965 376 o ; LBA suivante ; 29,7 / 35,6 / ≥70,9 s | 1er PLAY, stable, LED verte fixe | PASS |
| Q47-04 PAUSE 120 s | 124,5 s ; drain 1 989 504 o ; aucun événement USB ; ≥95 s ensuite | 1er PLAY, stable, LED verte fixe | PASS |
| Q47-05 STOP 5 s | 6,4 s ; une ouverture, REBASE | 1er PLAY, stable, pas de redémarrage seul | PASS |
| Q47-06 STOP 60/120 s | 60,6 / 123,8 s ; une ouverture et un REBASE chacun | idem | PASS |
| Q47-07 dix STOP/PLAY | silences 57,6–65,0 s ; 10 ouvertures, 10 REBASE ; ≥30,4 s après chaque | 10 au 1er PLAY, stables, LED verte fixe | PASS 10/10 |
| Q47-08 PAUSE HTTPS 60/120 s | 60,7 / 121,4 s ; drain 989 952 / 1 938 432 o ; 35,6 / ≥85,5 s ensuite | 1er PLAY, stable, LED verte fixe | PASS |
| Q47-09 STOP HTTPS 60/120 s | 61,3 / 121,7 s ; une ouverture, REBASE | 1er PLAY, stable, pas de redémarrage seul, LED verte fixe | PASS |
| Q47-10 coupure courte (Reconnect UniFi) | tampon épuisé ; un détachement/rattachement ; lecture ~9 s après la perte | son revenu seul ~10 s ; LED finale verte fixe | PASS |
| Q47-11 perte WAN (câble) | aucune perte Wi-Fi ; détachement sur famine ; ~2 min d'échecs DNS ; HTTP 200, rattachement, lecture ~3 s après | revenu seul « très rapidement », clair ; LED non rapportée | PASS |
| Q47-12 perte Wi-Fi (blocage UniFi) | Wi-Fi absent ~132 s ; lecture ~6 s après son retour ; un rattachement | revenu seul ; LED revenue au vert ; état pendant la coupure non observé | PASS |
| Q47-13 perte réseau pendant STOP | réseau absent ~196 s ; aucun détachement ; aucune lecture pendant 280 s ; un REBASE au PLAY ; ≥78 s ensuite | pas de son 60 s après déblocage, revenu au PLAY | PASS |
| Q47-14 station pendant drain (HTTP→HTTPS) | disque hors bus 1,7 s ; nouvelle session ; relecture automatique | station 2 seule, démarrage seul, LED verte fixe | PASS |
| Q47-15 borne UniFi (borne débranchée) | ~21 s sans lecture ; un détachement/rattachement ; reprise automatique | borne 2 → 1 confirmée ; son stable ; LED verte | PASS (perte brutale de borne, pas une itinérance sans panne) |
| Q47-16 30 min | 1 800 s ; 15 999 o/s ; avance 54 400–65 664 o ; silence max 279 ms ; aucun autre message | « 1h20 sans problème, son parfait, LED verte » | PASS |

Après la récupération de Q47-15, la trace couvre 84 minutes à 16 000 o/s (avance 51 584–67 456 o, silence max
280 ms) sans autre message que les lignes de lecture et de suivi.

**Reprises après PAUSE ou STOP : 24 au premier PLAY déclaré (9 PAUSE, 15 STOP), plus la reprise de Q47-13.
Aucun second PLAY, aucun échec.**

## Observations pour la revue

- **ZEROFILL (3)** : Q47-12, Q47-11 et Q47-15, `command_elapsed` ≈ 5 s, sur la lecture restée en attente après le
  détachement pour famine. Dans les trois cas la commande se termine `st=abort` à la reconnexion. La trace ne dit pas
  si des octets nuls ont atteint l'hôte. Déjà observé avec le candidat 2. Non classé en défaut.
- **LED et R5** : en Q47-13, après le retour du flux pendant le STOP, le journal garde la LED verte pulsante jusqu'à
  `fresh prebuffer accepted, ready`, après PLAY. C'est le comportement décrit dans `docs/usb-resume.md`.
  L'état pulsant n'a pas été confirmé visuellement.
- **Nouvel essai à la réouverture** : aucun refus ne s'est produit ; `REBASE on explicit head retry` n'apparaît pas.
  Ce chemin, dont le cas des LBA 261–263, **n'est pas vérifié sur le matériel** par ce candidat.
- L'absence de refus sur 15 STOP ne prouve pas qu'il ne peut plus se produire, ni qu'elle vient des corrections.
- Pile : aucun reset ni panique observé ; l'usage maximal réel reste non mesuré.

## Écarts au protocole

1. Q47-14 exécuté avant Q47-08 pour éviter un changement de station supplémentaire.
2. Q47-03, premier essai : 29,7 s de lecture après reprise au lieu de 30.
3. Retour à la station 1 par l'exécutant après Q47-09.
4. La première manipulation prévue pour Q47-11 (blocage UniFi) a produit une perte Wi-Fi : comptée comme Q47-12.
5. Q47-15 réalisé en débranchant la borne 2. Son rebranchement a été demandé avant Q47-16 ; non confirmé.
6. Durées de coupure réseau différentes des consignes ; la trace fait foi.

## Contrôles sur la capture complète (3,08 h)

`lost=0` ; intervalle maximal entre lignes `S` 1 098 ms ; aucune ligne `ERROR`, `panic`, `IncompleteBody` ni trace
de reset (démarrage dans `boot.log`) ; aucune commande avec statut d'échec numérique ; 5 commandes abandonnées
(changement de station, Q47-10, Q47-12, Q47-11, Q47-15) ; 4 détachements pour famine et 4 sessions conservées
au rattachement (Q47-10, 12, 11, 15) ; 3 `ZEROFILL` ; 20 `REBASE on read of sector 0`. Les `WARN` sont les pertes
et échecs Wi-Fi, 4 connexions HTTP abandonnées sans données et les 3 `ZEROFILL`. La capture a débuté après un
arriéré de 10 960 octets non inclus.

## Comparaison avec les candidats précédents

| | Candidat 1 | Candidat 2 | Candidat 3 |
|---|---|---|---|
| STOP | blocage durable observé | 2 reprises au 2e PLAY sur 12 comptés ; non accepté | 15 sur 15 au 1er PLAY |
| PAUSE | réussies sur les essais faits | un arrêt après reprise en HTTPS | 9 sur 9, dont 2 en HTTPS |
| Campagne | suspendue à Q47-06 | arrêtée par l'opérateur | 16 scénarios exécutés |

Les critères et scénarios diffèrent d'un candidat à l'autre ; ces échantillons ne permettent pas de taux.

## État et verdict

**Campagne instrumentée : 16 scénarios sur 16 PASS, avec les réserves ci-dessus. Verdict GO/NO-GO non rendu :
la validation du firmware nominal reste à faire et exige une autorisation de livraison distincte.** La carte porte
l'image instrumentée ; station 1 sélectionnée ; capture arrêtée. PR #48 non fusionnée, issues non fermées.

| Preuve | Contenu |
|---|---|
| [`delivery.log`](evidence-candidat-3/delivery.log), [`delivery-attempt1.log`](evidence-candidat-3/delivery-attempt1.log) | livraison |
| [`boot.log`](evidence-candidat-3/boot.log) | démarrage |
| [`uart-full.log.gz`](evidence-candidat-3/uart-full.log.gz) | capture continue, adresses et nom du réseau masqués |
