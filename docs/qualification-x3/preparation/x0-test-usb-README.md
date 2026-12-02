# Fichiers de référence pour l'essai sur clé USB (Metronic 477144)

**Usage local de test : extraits d'une radio, à ne pas commiter ni publier.**

Source : une seule connexion au flux public Adroit Jazz Underground, le 2026-12-01 (fin 09:09:05 UTC), sans
métadonnées ICY. Capture : 672,7 s, 28 029 trames contiguës.

| | A : VBR conventionnel | B : extrait brut |
|---|---|---|
| Fabrication | même passage décodé puis réencodé (LAME V0 par PyAV 19.0.2, stéréo) | tranche d'octets exacte de la capture, sans réencodage |
| Taille (octets) | 20 968 344 | 20 701 152 |
| Durée | 667,7 s (11 min 8 s) | 667,6 s (11 min 8 s) |
| Format | MPEG-1 couche III, 48 kHz, stéréo (mode 0), sans CRC | identique |
| Débit moyen | 251,2 kbit/s (surtout 224 à 320) | 248,1 kbit/s (surtout 192 à 320) |
| Métadonnées | en-tête Xing de l'encodeur, sans ID3 | aucune (ni Xing, ni ID3) |
| Début | `main_data_begin` = 0 | `main_data_begin` = 481 |

SHA-256 :

- A : `39961b2cd309a5b13ff2074a94f14303b6760d87f4e3150d63e7c2c7186847f1`
- B : `8acd37699b6a754edd5eadb3688bcd6b8dd368c2d6e2124e43b29b5969b20bd8`

## Premières trames (position en octets : kbit/s, taille, `main_data_begin`)

| Trame | A | B |
|---|---|---|
| 1 | 0 : 64, 192, 0 (trame Xing, sans audio) | 0 : 224, 672, 481 |
| 2 | 192 : 320, 960, 0 | 672 : 224, 672, 485 |
| 3 | 1152 : 256, 768, 226 | 1344 : 224, 672, 479 |
| 4 | 1920 : 256, 768, 380 | 2016 : 224, 672, 472 |
| 5 | 2688 : 224, 672, 453 | 2688 : 224, 672, 475 |
| 6 | 3360 : 256, 768, 423 | 3360 : 224, 672, 473 |

## Vérifications faites (FFmpeg via PyAV, pas le Metronic)

- Chaîne de trames sans rupture ni octet résiduel dans A et B ; B est identique à la tranche de la capture.
- A : décodage complet sans exception ni message.
- B : décodage complet sans exception (un seul message, sur l'estimation de durée). Comparé au même passage
  décodé avec les données précédentes : 1re trame silencieuse, 2e dégradée, trames 3 à 38 identiques (les suivantes
  non comparées). Un décodeur tolérant masque donc le début ; cela ne dit rien du comportement du Metronic.

## Ce qui distingue A de B

Pas seulement le début : A a subi un second encodage, par un autre encodeur, et porte un en-tête Xing. Un écart de
résultat entre A et B ne pourra donc pas être attribué au seul `main_data_begin`.

## Protocole

Même clé FAT16, **un seul fichier à la fois**, nommé `RADIO.MP3`, à la racine, sans autre fichier audio.
Après chaque copie : éjecter proprement. Si possible, vérifier l'empreinte du fichier sur la clé.

Le lecteur peut mémoriser une position, y compris d'un support à l'autre sous le même nom (hypothèse à surveiller) :
**noter le compteur** au démarrage et après chaque reprise. Chaque fichier dure 11 min 8 s ; arrêter et signaler si
le compteur approche 10 min.

1. **Démarrage à froid** : lecteur éteint, clé insérée, allumage. Noter si le son démarre seul ou après un PLAY.
2. **Cycle**, au plus 10 par fichier : lecture audible depuis au moins 30 s, STOP, 60 s, **un seul PLAY**.
   Réussite : son au premier PLAY, puis 30 s de lecture continue.
3. Après un échec, les PLAY de récupération sont notés à part (au plus 3, un par un) et ne changent pas le résultat.
   Si le son ne revient pas, arrêter la série.

Même procédure et mêmes durées pour A et B. Ne pas changer de clé entre les deux.

## Fiche

Démarrage à froid A : ______ compteur : ____    Démarrage à froid B : ______ compteur : ____

| Cycle | A : 1er PLAY (OK/KO) | A : récupérations | A : compteur | B : 1er PLAY (OK/KO) | B : récupérations | B : compteur |
|---|---|---|---|---|---|---|
| 1 | | | | | | |
| 2 | | | | | | |
| 3 | | | | | | |
| 4 | | | | | | |
| 5 | | | | | | |
| 6 | | | | | | |
| 7 | | | | | | |
| 8 | | | | | | |
| 9 | | | | | | |
| 10 | | | | | | |

## Limites de l'essai

La clé ne fournit aucune trace des lectures : seul le résultat audible est observé. Des réussites n'excluent pas un
échec intermittent et ne désignent pas à elles seules StreamBeWI ; un échec ne prouve pas que le mécanisme est le même.
