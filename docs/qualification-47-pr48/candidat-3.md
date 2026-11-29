# Candidat matériel 3 — préparation

**État : préparé et publié. Non livré, non testé sur le matériel.** Les dossiers des candidats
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
  Aucun accès au banc pendant cette préparation.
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
