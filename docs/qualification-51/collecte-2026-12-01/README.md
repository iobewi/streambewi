# Collecte complémentaire sur `670bb4b` : comparaison des ouvertures

**Résultat principal : aucune caractéristique observée n'est à la fois commune à tous les échecs et absente de
toutes les réussites**, ni dans les octets MP3 (en-têtes et information latérale), ni dans la séquence et les
délais des commandes, ni dans le mapping du tampon. La cause n'est pas établie.

**Objectif strict non atteint** : aucune réussite au premier PLAY d'essai après STOP (3 essais, 3 échecs ; cycles 4
et 5 non exécutés, fin demandée par l'opérateur). Les réussites comparées sont des PLAY de préparation ou de
récupération, qui empruntent le même chemin firmware (`explicit_retry` depuis Overwrite).

## Cadre

- Firmware déjà installé : `670bb4b`, application `176b93c2…8993`. Aucun flash, redémarrage commandé, accès à la
  flash ni changement de configuration. L'identité repose sur la livraison vérifiée précédente ; la flash n'a pas
  été relue.
- Session de console et API en lecture seule, 08:08:48 à 08:34:58 UTC. Première tentative refusée
  (`404 device_disconnected`) sans accès à la carte.
- La carte avait redémarré avant cette session (visible dans l'historique) ; **cause inconnue**, non commandé.
- Adroit Jazz Underground (station 3).

## Échantillons

| Nom | Quand (UTC, réception) | Contexte avant le PLAY | Observation opérateur | Issue |
|---|---|---|---|---|
| D-ok | veille, 07:50 | branchement du lecteur | « le son a demmarer seul » | OK |
| H-E | veille, 07:53 | essai après lecture établie | « le play n'a pas repris du premier coup » | KO |
| D-ko | historique | démarrage de la carte, sans PLAY | « il est au repos ! pas de son ! » | KO |
| P0 | 08:13:44 | préparation, après D-ko | « Play son ok » | OK |
| E1 | 08:18:04 | essai 1, après lecture établie | « pas de son » | KO |
| R1a | 08:20:58 | récupération, après E1 | « non toujours rine ! » | KO |
| R1b | 08:22:39 | récupération, après R1a | « son ok » | OK |
| E2 | 08:26:30 | essai 2, après lecture établie | « play encore en echec » | KO |
| R2a | 08:27:50 | récupération, après E2 | « son toujours ko !!!!!! » | KO |
| R2b | 08:29:35 | récupération, après R2a | « son ok » | OK |
| E3 | 08:31:40 | essai 3, après lecture établie | « le son n'est pas revenu ! » | KO |

Neuf ouvertures par PLAY (H-E, E1 à E3, R1a, R2a en échec ; P0, R1b, R2b réussies) sont directement
comparables. D-ok et D-ko sont des démarrages et sont gardés à part. Après E3, aucune récupération n'a été faite.

## Faits observés

Tableaux complets : `evidence/comparaison.txt` (reproductible avec `openings.py`).

### Séquence MSC

- Les **neuf PLAY** montrent la même séquence : LBA 259, 1, 259, puis **261, 261, 262, 263, 261** (un bloc par
  commande). Toutes les commandes tracées finissent `Completed`.
- Délais indiscernables à cette résolution (horodatage firmware en ms) : des métadonnées à la première lecture du
  début, 64 à 79 ms avant ; durée des cinq lectures, 79 à 96 ms (échecs) contre 72 à 95 ms (réussites) ; intervalles
  entre commandes 4 à 20 ms dans les deux groupes.
- Les démarrages (D-ok, D-ko) ont une séquence de métadonnées différente (LBA 0 trois fois d'abord) ; leurs
  captures sont tronquées.

### Mapping

Pour les neuf PLAY : une seule origine par ouverture, chaque secteur à `origine + index × 512`, mode Protected,
`ReadyAudio`, trame confirmée, origine à 64 608 à 65 472 octets du direct, au moins 28 608 octets de marge avant
écrasement. Aucune différence entre réussites et échecs. Les deux lectures capturées du secteur 0 sont identiques
dans les onze ouvertures. Les octets de la cinquième lecture ne sont pas capturés ; son identité se déduit du
mapping et de la marge.

### MP3 (1 536 premiers octets)

Tous : MPEG-1 couche III, 48 kHz, stéréo (mode 0), sans CRC ni bourrage, trames alignées et contiguës, une seule
trame complète au moins, et **première trame dépendante du réservoir**.

| Ouverture | Issue | Trame 1 : kbit/s / octets / `main_data_begin` | Trame 2 : kbit/s / octets / `main_data_begin` |
|---|---|---|---|
| H-E | KO | 224 / 672 / 491 | 320 / 960 / 424 |
| E1 | KO | 224 / 672 / 490 | 256 / 768 / 435 |
| E2 | KO | 256 / 768 / 445 | 320 / 960 / 350 |
| E3 | KO | 256 / 768 / 436 | 224 / 672 / 480 |
| R1a | KO | 320 / 960 / **433** | 256 / 768 / 352 |
| R2a | KO | 256 / 768 / **419** | 224 / 672 / 499 |
| P0 | OK | 256 / 768 / 410 | 256 / 768 / 412 |
| R1b | OK | 320 / 960 / 228 | 320 / 960 / 364 |
| R2b | OK | 256 / 768 / **433** | 256 / 768 / 455 |
| D-ko | KO | 320 / 960 / **370** | 256 / 768 / 310 |
| D-ok | OK | 256 / 768 / **372** | 320 / 960 / 368 |

Caractéristiques examinées, aucune ne sépare les groupes :

- **`main_data_begin`, première trame** : R2b réussit à 433, comme R1a qui échoue, et au-dessus de R2a (419). D-ko
  échoue à 370, sous D-ok (372). **Un seuil simple est contredit.**
- **Débit et taille** : 256 et 320 kbit/s dans les deux groupes. 224 kbit/s en première trame n'apparaît que dans
  des échecs, mais seulement dans deux (H-E, E1).
- **Troisième en-tête visible dans les 1 536 octets** : seulement dans des échecs (E1, E3, R2a), absent des autres.
- **Types de blocs** : blocs courts en première trame dans R1a et D-ko seulement.
- **`scfsi`, `global_gain`, `big_values`, longueurs `part2_3`** : valeurs recouvrantes.

### Contexte avant le PLAY

| Avant le PLAY | KO | OK |
|---|---|---|
| Lecture établie, puis STOP (H-E, E1, E2, E3) | 4 | 0 |
| Ouverture précédente arrêtée après trois secteurs (R1a, R2a, P0, R1b, R2b) | 2 | 3 |

C'est le seul écart marqué : toutes les réussites suivent une ouverture arrêtée. **Ce n'est pas une
caractéristique commune aux échecs** (R1a et R2a échouent dans le même contexte que les réussites). Sur neuf
essais, test exact de Fisher bilatéral p ≈ 0,17, calculé après coup : compatible avec le hasard. De plus,
`0ff62a2` avait réussi trois PLAY consécutifs après une lecture établie (F04, cycles 1 à 3, sans instrumentation ni
traces par commande).

### Après la cinquième lecture

- **Échecs par PLAY (6/6) : aucune autre lecture.** Déduction : la file de 24 événements est pleine après la
  cinquième lecture et chacun signale exactement `dropped=2`, les deux événements du passage en Overwrite. La
  position consommée reste à l'origine + 1 536 octets aux relevés suivants quand ils existent.
- **Réussites par PLAY (3/3) : au moins une commande de plus.** `dropped=6` : trois événements refusés (file
  pleine), un marqueur de budget épuisé, puis les deux de l'Overwrite. La lecture continue ensuite.
- Cet écart de pertes **décrit l'issue** ; il ne l'explique pas.
- P0, R1b et R2b ne journalisent aucun `REBASE on read of sector N` après la réouverture, et les positions
  atteintes (secteurs 10144, 5984, 2464) concordent avec une lecture continue depuis le début au débit du flux. On
  en déduit qu'aucun saut vers une position éloignée n'a été nécessaire. D-ok, lui, a sauté au secteur 78760.

## Pertes diagnostiques

| Ouvertures | Pertes signalées | Conséquence |
|---|---|---|
| H-E, E1, E2, E3, R1a, R2a | 2 chacune | seuls les événements d'entrée en Overwrite (déduction) |
| P0, R1b, R2b | 6 chacune (lot signalé au STOP suivant) | tout ce qui suit la cinquième lecture est inconnu |
| D-ko | 16 | fin de la séquence inconnue ; l'absence d'autre lecture n'est pas déductible, seule la position consommée figée est observée |
| D-ok (veille) | 24 et budget épuisé | commandes 11 à 19 inconnues |

Secteurs bruts : quatre complets (16 fragments sur 16) pour chacune des onze ouvertures.

Journal de la session : aucun `ERROR`, plantage, ZeroFill, récupération USB ni réinitialisation de bus dans la
capture en direct ; les huit `WARN` sont les compteurs de pertes. Aucune perte UART signalée par IDLab.

## Démontré, déduit, hypothèses

**Observé** : mapping cohérent et données récentes pour les neuf PLAY ; même séquence de cinq lectures et délais
recouvrants ; trames valides et dépendantes dans les deux groupes ; aucune des caractéristiques examinées ne sépare
les groupes.

**Déduit** : après un échec par PLAY, le lecteur n'envoie plus de READ(10) ; après une réussite, il en envoie au
moins un de plus.

**Hypothèses, non tranchées** :

1. *Acceptation du contenu par le décodeur.* Parmi les variables observées, les octets audio diffèrent à chaque
   ouverture, et la décision du lecteur tombe après les avoir reçus. Aucun trait des en-têtes ne l'explique ; le
   contenu compressé lui-même n'a pas été décodé. Ni confirmée ni exclue.
2. *État interne du lecteur* (reprise mémorisée, contexte après une lecture établie). Invisible côté
   périphérique ; l'écart de contexte ci-dessus ne suffit pas à l'établir.
3. *Temporisation sur le bus.* Rien de visible en millisecondes côté firmware ; le bus n'est pas observé.

Un simple seuil sur le réservoir est contredit ; un effet probabiliste ou combiné à autre chose ne l'est pas.
Rien ne permet de conclure sur le VBR.

## Ce que ces données ne peuvent pas trancher

Chaque ouverture reçoit un contenu différent, au gré du direct : contenu et état du lecteur varient en même temps.
Les séparer demanderait de **maîtriser le contenu présenté** (même début rejoué plusieurs fois). Aucun essai n'est
engagé ni choisi ici.

## Preuves

`evidence/` : capture en direct horodatée, historique récupéré, journal de session, comparaison, `SHA256SUMS`. La
comparaison utilise aussi `../evidence/uart-horodate.sanitized.log` (veille). Commande, depuis ce dossier :

```
python3 openings.py ../evidence/uart-horodate.sanitized.log evidence/historique-uart.sanitized.log evidence/uart-horodate.sanitized.log
```

Les extraits `OPEN_DIAG_RAW` sont de courts fragments du flux radio public. Les journaux non nettoyés ne sont pas
publiés. Les jetons IDLab collés dans la conversation doivent être révoqués.

## État laissé

Contrôle IDLab libéré à 08:34:58 UTC. Après E3, aucune récupération : le lecteur était silencieux au dernier
constat. Firmware et configuration inchangés. Aucune fusion, aucune issue clôturée.
