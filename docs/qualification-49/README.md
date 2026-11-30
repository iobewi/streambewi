# Qualification complémentaire MSC / streaming VBR (#49, pour #31 et #33)

**Campagne exécutée. F01 PASS, F02 FAIL, F03 PASS, F04 FAIL, F05 PASS, F06 PASS.**
Recommandation : **maintenir #31 et #33 ouvertes** (section 12). Aucune correction logicielle ; décision au
mainteneur. Aucune issue fermée, `main` inchangée.

Suites : [analyse des ouvertures abandonnées](analyse/ouvertures-abandonnees.md) et
[préparation de la clôture](cloture.md).

## 1. Candidat matériel

| Élément | Valeur |
|---|---|
| Référence logicielle | `main` `ea1ea94110c7d6ea7a9a231d6350b02586b4fbb5` ; arbre identique à celui de `ac5ab8a` (code audité, PR #48) |
| Firmware installé | **candidat 3 nominal**, portage classique : `qual/47-pr48-classic`, `7ec47f44b332df2f2d272f63ea0d95458e19ce5a`, `board-devkitc-1` |
| Application à `0x50000` | 1 241 632 octets, SHA-256 `f0c52667833c013b021ec2021a1f03104d841ee7df35ad2de933a38fa0ca77ec` |
| Dépendances | `rust-mcu-libs` `876d140` (Wi-Fi #113) ; `iobewi-rolling-stream` et `iobewi-mp3-framer` `3e6c8b6` |
| Matériel | `board_1`, ESP32-S3 DevKitC-1 N16 ; Metronic 477144 ; partitionnement classique, sans OTA |

Ce n'est pas une compilation de `main` : partitionnement et une partie des dépendances diffèrent. Les différences
sont détaillées dans le
[rapport du candidat 3](https://github.com/iobewi/streambewi/blob/528859c61f02dfce51f2ccdabccd0c6101607abb/docs/qualification-47-pr48/candidat-3.md),
qui porte aussi les résultats logiciels.

## 2. Transition de l'image instrumentée à l'image nominale

Le mandat désignait l'image instrumentée (`005b2a99…`) comme dernière livrée. Elle a été remplacée ensuite, sur
autorisation de l'opérateur, après la campagne de #47. Heures de cette section et des journaux : horloge du poste
d'exécution ; la console IDLab de l'opérateur affiche une heure de plus.

| Étape | Preuve |
|---|---|
| Campagne instrumentée 16/16 | rapport du candidat 3 (SHA ci-dessus) ; il précède la livraison nominale |
| 29/11, première tentative | `404 device_disconnected`, sans action : [journal](evidence/transition/delivery-nominal-attempt1.log) |
| 29/11 21:23–21:31, livraison | MAC conforme ; application précédente `005b2a99…` lue et vérifiée ; écriture en un bloc ; relecture `f0c52667…` ; bootloader et table inchangés ; configuration identique avant/après (`9eeca167…`) ; un reset : [journal](evidence/transition/delivery-nominal.log), [démarrage](evidence/transition/boot-nominal.log) |
| 29/11 ensuite | environ 20 min de consommation régulière dans le journal, sans ligne de trace MSC ; **aucune confirmation sonore** : [journal](evidence/transition/uart-avant-49.log) |
| 29/11 21:52 → 30/11 07:29 | carte perdue par le banc ([événements](evidence/transition/events-avant-49.log)) ; au retour, nouveau démarrage. La console IDLab de l'opérateur le montre après « Nouvelle génération · reconnexion » (extrait transmis dans la conversation, non archivé). Cause non établie |
| 30/11 | l'opérateur confirme : « Aucun flashage depuis la livraison ». La flash n'a pas été relue |

La validation nominale prévue par #47 reste à consigner : les essais ci-dessous portent sur le firmware nominal,
sans la remplacer.

## 3. Stations et flux

Mesures faites depuis le poste le 30/11 avec [`streamfmt.py`](evidence/streamfmt.py) (en-têtes de trames).

| | CBR (station 1, initiale, HTTP) | VBR (station 3, ajoutée, HTTPS) |
|---|---|---|
| Nom, URL | Mon petit France Inter, `http://icecast.radiofrance.fr/monpetitfranceinter-midfi.mp3` | Adroit Jazz Underground, `https://icecast.walmradio.com:8443/jazz` |
| Extrait | 836 trames, 20 s | 3 056 trames, 73 s |
| Format | MPEG-1 Layer III, 48 kHz, joint stereo | MPEG-1 Layer III, 48 kHz, stereo |
| Débit | 128 kbit/s constant | 224 / 256 / 320 kbit/s, moyenne 262 |
| Trames | 384 octets | 672 à 960 octets |
| `main_data_begin == 0` | aucune trame | aucune trame |

SHA-256 des extraits : CBR `737a5a0463fd3a0d54795d4c22f154fe6c5bd1aca9afd4634650404b92347ed3`, VBR
`b03f4385f963bc537a6ebe674f5e5ef460ce90b8477363fb61e1da912615b5e7` (extraits non conservés dans le dépôt).
La station 2 (France Inter La musique d'Inter, HTTPS) est conservée. Configuration initiale : stations 1 et 2,
sélection 1, LED 36. **À restaurer en fin de campagne**, avec accord de l'opérateur.

## 4. Instrumentation et limites

Le firmware nominal journalise démarrage, flux, session, `REBASE`, drain, `ZEROFILL` et un relevé de progression
environ par minute. Il ne montre ni READ(10), ni LBA, ni statut CSW, ni suspend/reset USB. Les lignes du firmware
ne sont pas horodatées ; les heures de réception sur le poste sont parfois retardées de plus d'une minute. La
console IDLab horodate à la réception. « API en lecture » signifie une lecture du fichier depuis moins de 6 s ; ce
n'est pas une preuve de son. La latence sonore n'a pas été mesurée.

Procédure : une session IDLab par scénario ; chaque `console.reset` envoyé à la demande, un par un, après le retour
de l'opérateur sur le précédent. Ni flashage, ni chargeur.

## 5. F01 — cinq redémarrages en CBR : PASS

| Reset | Lecture avant, environ | API en lecture | Octets consommés au premier relevé | Opérateur |
|---|---|---|---|---|
| 1 | 8 min 25 | 18,5 s | 946 304 | son revenu |
| 2 | 5 min 45 | 9,5 s | 945 920 | revenu seul, stable |
| 3 | 6 min 15 | 21,5 s | 945 792 | OK |
| 4 | 4 min 30 | 10,0 s | 944 128 | OK |
| 5 | 4 min | 21,1 s | 951 552 | OK |

Cinq démarrages ; aucun `WARN`, `ERROR`, panique, `ZEROFILL` ni perte signalée. LED rapportée une fois : « RAS de
bleu à vert ». **Aucun `REBASE` : le mécanisme de reprise à un offset mémorisé inaccessible (#31) n'a pas été
exercé.** Preuves : [`evidence/f01/`](evidence/f01/).

## 6. F02 — redémarrages en VBR : FAIL

Station ajoutée puis sélectionnée : flux HTTPS 200, disque revenu en 3,0 s, un court drain (10 464 octets) ; son
confirmé avant les resets. L'ancien refus d'Adroit pour excès d'en-têtes ne s'est pas reproduit.

| Reset | Lecture avant, environ | API en lecture | Opérateur | Reprise automatique |
|---|---|---|---|---|
| 1 | 2 min 10 | 11,1 s | « revenu et parfait » | PASS |
| 2 | 5 min 35 | 25,5 s | OK | PASS |
| 3 | 3 min 10 | 12,7 s | OK | PASS |
| 4 | 4 min 25 | 22,5 s puis plus de lecture à 29,0 s | aucun son ; lecteur à l'arrêt, numéro de fichier seul ; LED verte | **FAIL** |
| 5 | — | — | non exécuté | — |

### 6.1 Échec de reprise automatique (reset 4)

Session MSC ouverte (donc pas `NO-ENUM`), puis `consumer inactive, draining HTTP body` et plus de progression
pendant plus de 5 minutes, jusqu'à l'action de l'opérateur. Aucun `WARN`, `ERROR`, panique ni `ZEROFILL`.
Le premier échec TLS `clock not synchronized yet (SNTP)`, suivi d'un succès, apparaît aussi aux resets 1 à 3
réussis ; un court drain au démarrage apparaît aux resets 1 et 2, après quoi la lecture avait repris.
[Trace avant action](evidence/f02/r4-failure.uart.log).

### 6.2 Récupération manuelle réussie (distincte du verdict)

Un seul appui sur PLAY : « le son est revenu ». Le journal montre **`REBASE on explicit head retry`**, la fin du
drain (10 707 456 octets écartés), puis des relevés de progression.
[Trace avec récupération](evidence/f02/r4-with-recovery.uart.log). **Première observation matérielle, sur le
candidat 3, de ce mécanisme suivi d'une récupération sonore.** Elle ne change pas le FAIL.

### 6.3 Ce qui est établi, et ce qui ne l'est pas

Par le code installé (`retry_head`), le déclenchement implique : de 1 à 8 secteurs du fichier lus dans la session
(4 Kio au plus), aucun rebase de reprise d'offset (`shift == 0`), une nouvelle séquence d'ouverture reconnue après
au moins 2 s, et une origine plus récente disponible.

- Le mécanisme historique corrigé pour #31 (offset inaccessible) n'a donc pas été utilisé dans cette session.
- Le symptôme correspond à celui de #31 (pas de lecture durable après redémarrage).
- La signature historique de #33 (arrêt après 8 Kio ou ~12 s de lecture) ne correspond pas à ce qui est établi.
- La ressemblance avec les premières ouvertures abandonnées de #47 est probable, sans les LBA pour la confirmer.
- Le nouvel essai dépend d'une réouverture par le lecteur : celle-ci n'est apparue qu'après PLAY.
- **La cause de l'abandon est inconnue. Aucune causalité du VBR n'est établie** (1 échec sur 4 en VBR, 0 sur 5 en
  CBR : échantillons trop petits). Le drain est postérieur à l'arrêt des lectures.

Preuves : [`evidence/f02/`](evidence/f02/).

## 7. F03 — 15 minutes de lecture VBR : PASS

Début de la fenêtre à 08:28:09 (poste), sur une lecture déjà en cours depuis la récupération de F02. Jusqu'au
relevé de +899 s : aucune ligne autre que les relevés de progression ; avance 53 376 à 71 072 octets ; débit de
l'ordre de 262 kbit/s. Opérateur : « son stable, LED verte fixe ».

**Incident après la fenêtre**, daté par la [console IDLab](evidence/console-idlab-f03-f04.txt) : détachement sur
famine à 09:44:03 (console), environ 15 min 54 s après le début, rattachement à 09:44:05, réouverture au secteur 0
et lecture à 09:44:07. D'après le code, ce détachement suit une lecture en attente avec un producteur silencieux
depuis au moins 2 s. Aucune perte Wi-Fi ni erreur ou reconnexion HTTP journalisée. Cause de l'interruption des
données inconnue. Aucune intervention signalée ; l'opérateur n'a pas rapporté de coupure audible et ne l'a pas
exclue expressément. Signature différente de l'arrêt historique de #33. Preuves : [`evidence/f03/`](evidence/f03/).

## 8. F04 — STOP en VBR : FAIL au premier cycle

| Heure console | Trace | Opérateur |
|---|---|---|
| 09:48:25 | `consumer inactive` (STOP) | STOP |
| 09:49:26 | `REBASE on read of sector 0` ; lecture arrêtée, drain à 09:49:28 | 1er PLAY : aucun son |
| 09:49:37 | **`REBASE on explicit head retry`** ; arrêt, drain à 09:49:40 | 2e PLAY : aucun son |
| 09:52:10 | **`REBASE on explicit head retry`** ; lecture continue | 3e PLAY : son revenu |

L'association entre appuis et ouvertures repose sur l'ordre rapporté par l'opérateur ; la trace compte des
ouvertures. Le son après le 3e PLAY a d'abord été signalé absent, puis confirmé. Après la troisième ouverture,
1 999 360 puis 1 841 152 octets consommés en deux intervalles de 60 s. Aucun `WARN`, `ERROR`, détachement,
`ZEROFILL` ni redémarrage. Quatre cycles non exécutés.

**Établi :** d'après les conditions de `retry_head`, chacune des deux premières ouvertures s'est limitée à la zone
de début (8 secteurs au plus). **Le nouvel essai s'est déclenché au 2e PLAY sans rétablir le son**, puis au 3e avec
récupération : son déclenchement ne garantit pas la reprise. La reprise au premier PLAY n'est pas assurée.
**Non établi :** la cause des abandons. F02 et F04 sont survenus sur Adroit, qui diffère du CBR par le format, le
débit, le contenu et le serveur ; aucune causalité du VBR n'est établie.
Preuves : [`evidence/f04/`](evidence/f04/).

## 9. F05 — deux PAUSE de 120 s en VBR : PASS

Opérateur : « 2 au premier PLAY, son stable, LED verte fixe ». Deux drains avec entrée et sortie (3 678 240 et
3 776 592 octets écartés, compatibles avec ~2 minutes au débit moyen du flux). Après la seconde reprise, deux
intervalles de 60 s à ~1,8 Mo. Aucun `REBASE`, nouvel essai, détachement, reconnexion HTTP, `WARN`, `ERROR` ni
redémarrage. Les durées exactes n'ont pas été mesurées (réceptions retardées). Preuves : [`evidence/f05/`](evidence/f05/).

## 10. F06 — trois cycles CBR → VBR → CBR : PASS

Sélections envoyées par l'exécutant (autorisation : 7 au plus), une par une après retour de l'opérateur ; une
préparatoire vers la station 1, puis six comptées.

| Étape | Disque revenu | `REBASE` de reprise | Opérateur |
|---|---|---|---|
| préparation (CBR) | 1,5 s | — | nouvelle station seule, son revenu seul |
| 1 VBR | 3,0 s | — | station changée, son correct |
| 1 CBR | 1,5 s | — | OK |
| 2 VBR | 3,1 s | **secteur 4056** | OK |
| 2 CBR | 1,5 s | — | son OK |
| 3 VBR | 2,8 s | **secteur 4360** (court drain, 26 112 o) | OK |
| 3 CBR | 1,5 s | — | « Dernier F06 OK » |

L'opérateur avait pour consigne de ne pas toucher au lecteur et de signaler tout PLAY nécessaire ou retour de
l'ancienne station ; aucun n'a été signalé. Aucun nouvel essai, détachement pour famine, `WARN`, `ERROR`,
`ZEROFILL` ni redémarrage. Les positions demandées (environ 2,08 et 2,23 Mo) correspondent approximativement aux
quantités lues dans la session CBR précédente : corrélation compatible avec une position mémorisée par le lecteur.
Preuves : [`evidence/f06/`](evidence/f06/).

## 11. Restauration

Avec accord de l'opérateur, station Adroit supprimée. Par l'API : liste des stations (identifiants, noms, URL,
logos), sélection (1) et réglage LED (36) identiques au relevé précédant l'ajout. Sessions IDLab fermées.

## 12. Verdicts et recommandations

### #31 — reprise après redémarrage

- **Redémarrages : 8 reprises automatiques audibles sur 9** (CBR 5/5 ; VBR 3/4, cinquième non exécuté). **1 échec.**
- **Mécanisme corrigé (offset mémorisé inaccessible) :** jamais déclenché lors des 9 redémarrages. **Exercé deux
  fois lors de changements de station (F06), avec confirmation sonore.** Il peut donc fonctionner sur ce candidat ;
  cela ne le démontre pas après un redémarrage.
- **Anomalie résiduelle :** F02, aucun son après redémarrage malgré une session ouverte ; au plus 4 Kio lus ;
  récupération au PLAY par le nouvel essai.
- **Recommandation : maintenir ouverte.** Le symptôme de l'issue s'est reproduit. Le mainteneur peut décider de
  distinguer le mécanisme corrigé (PR #32) du symptôme résiduel.

### #33 — arrêt des commandes en lecture, VBR

- Lecture continue de 15 minutes : PASS (incident de famine après la fenêtre, récupéré sans intervention signalée).
- STOP : **FAIL** au premier cycle (son au 3e PLAY). PAUSE : 2/2. Changements de station : 3 cycles sur 3.
- **Défaut historique** (arrêt après ~8 Kio ou ~12 s de lecture) : non reproduit sous une forme établie. Les
  abandons de F02 et F04 restent dans la zone de début ; sans READ(10) ni événements de bus, on ne peut pas dire
  s'ils relèvent du même défaut.
- **Recommandation : maintenir ouverte.** Un arrêt des lectures inexpliqué subsiste sur ce flux. La
  non-reproduction du motif historique ne prouve pas sa disparition.

### Anomalie commune à instruire : ouverture abandonnée par le lecteur

| | F02 (redémarrage) | F04 (STOP) |
|---|---|---|
| Ouvertures abandonnées dans la zone de début | au moins 1 | au moins 2 |
| Nouvel essai (`retry_head`) | déclenché au PLAY, **son rétabli** | déclenché au 2e PLAY **sans effet**, puis au 3e avec reprise |
| Reprise sans action | non | non |

- Le nouvel essai ne s'exécute qu'à une réouverture par le lecteur ; il ne garantit pas la reprise.
- **Causalité du VBR non établie.** Dans cette campagne les deux échecs sont sur Adroit, qui diffère du CBR par le
  format, le débit, le contenu et le serveur. Des premières ouvertures refusées avaient aussi été observées **sur la
  station CBR** avec les candidats 1 et 2 de #47 (firmwares différents) ;
  [dossier #47](https://github.com/iobewi/streambewi/tree/528859c61f02dfce51f2ccdabccd0c6101607abb/docs/qualification-47-pr48).
- Ressemblance avec les refus de #47 probable, sans LBA sur le firmware nominal pour la confirmer.
- Toute récupération sans PLAY devrait distinguer cet arrêt d'un STOP volontaire : décision de conception.

### Portée pour #47 (close)

Ces essais sont les premiers confirmés à l'oreille sur le firmware nominal. Ils comprennent **un échec après
STOP**. La récupération réseau, prévue dans la validation nominale, n'y a pas été rejouée ; un seul détachement sur
famine, après F03, s'est résorbé.

## 13. Limites

- Firmware nominal : ni READ(10), LBA, statut CSW, ni suspend/reset USB. La cause des abandons ne peut pas être
  établie avec ces traces. Une instrumentation ne se justifierait que pour une question précise, avec nouvelle
  autorisation de livraison.
- Petits échantillons : aucun taux ; la non-reproduction ne prouve pas la disparition.
- Latence sonore non mesurée. LED rapportée à certaines étapes seulement.
- Portage classique : pas une compilation de `main`.

## 14. Écarts au protocole

1. Le 30/11 vers 07:31, l'exécutant a pris le contrôle exclusif de la carte et lu la console **avant
   autorisation**, avant d'avoir lu les consignes IDLab pour agents. Une capture lancée pour la validation nominale
   de #47 tournait aussi encore. Aucune commande envoyée à la carte ; capture arrêtée.
2. Firmware nominal au lieu de l'instrumenté prévu par le mandat (l'issue #49 admet les deux).
3. Durées de lecture avant reset supérieures aux durées annoncées, selon le rythme des échanges.
4. F02 arrêté après le reset 4 ; le cinquième n'a pas été exécuté. F04 arrêté au premier cycle ; ses quatre autres
   cycles n'ont pas été exécutés.
5. Les jetons de carte ont transité par la conversation et, avant F01, par des variables d'environnement en ligne de
   commande ; ils sont à révoquer en fin de campagne.
