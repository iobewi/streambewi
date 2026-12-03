# Mode par défaut sans PSRAM : b0f89ad + tampon TCP RX 16 Kio — board_1, 2026-12-03 (UTC)

## Changement
b0f89ad, une seule ligne : tampon TCP RX 4 096 -> 16 384 octets (`app/src/stream.rs`, patch `rx16-sram.patch`).
Ring 96 Kio en SRAM, index 1 024, algorithmes et rust-mcu-libs inchangés. Non commité, non poussé, sans PR ni CI.

## Vérifications locales
- b0f89ad reconstruit à l'identique (2241f01b).
- Tests hôtes 221/221, clippy et rustfmt propres.
- Sections mémoire identiques à b0f89ad ; chargeur et table identiques.

| Image | Empreinte |
|---|---|
| Normale (sram16) | da9003b50ab34d739b20e24b4f4a0b502865b112e144ac6ba54ba61892c7c61e |
| À sonde mémoire | d9b601f30adb508a5e0d5d10c443393f77a448547483a1bc7b21b6165096a91d |
| Retour (b0f89ad) | 2241f01b32a9335559b417efcaea743ea531b76657a091b6e81d13f4e7fc34eb |

## Essais matériels
| Essai | Résultat |
|---|---|
| TorontoCast, 5 min | PASS : ~40 000 o/s, avance 81,5–82,2 ko, aucune coupure, aucune session recommencée, aucun REBASE |
| TorontoCast STOP 60 s / PLAY | PASS 2/2 (limité à 2 cycles en accord avec l'opérateur) |
| France Inter, ~6 min | PASS : ~16 000 o/s, son propre |
| Jazz continu, ~6 min | PASS : son ok, aucun REBASE ni erreur après la bascule |
| Mode configuration | PASS : récupération BOOT, point d'accès, reconfiguration, flux, retour en mode normal après reset |

Débit TorontoCast : calculé sur la cadence de 60 s des relevés du firmware (2,40 Mo par relevé) ; les horodatages de la
capture étaient irréguliers et n'ont pas été utilisés.

## Mémoire (image à sonde)
| Mesure (octets) | Mode normal, ~7 min de charge | Mode configuration, ~2 min |
|---|---|---|
| Tas total | 155 664 | 155 664 |
| Pic du tas | 141 244 | 147 560 |
| Minimum libre | 14 420 (9,3 %) | **8 104 (5,2 %)** |
| Libre en région 0 (81 920), dernier relevé | 156 | 96 |
| Pile réservée / maximum | 38 720 / 33 120 | 38 720 / 29 584 |
| Marge de pile | **5 600** | 9 136 |

Image normale : pile réservée 44 072 ; marge d'environ 10 900 octets, déduite et non mesurée.
Aucun panic, échec d'allocation ni reset imprévu.

## Observations
- Mode normal : aucun WARN/ERROR, 1 REBASE pendant la charge.
- Mode configuration : 4 WARN `esp_wifi_internal_tx` 12309 avant la saisie du Wi-Fi (cause non analysée) ;
  première connexion TLS refusée car horloge non synchronisée, seconde réussie.
- Capture UART : arrêt parfois lent et une relance refusée (device_busy).

## Non couvert
Écoute de plusieurs heures, pannes réseau, charge web en mode configuration, comparaison mémoire avec b0f89ad
(image de référence à sonde construite, non livrée), STOP/PLAY VBR (hors périmètre).

## Conclusion
- Le tampon de 16 Kio seul corrige le débit sur TorontoCast : la PSRAM n'est pas nécessaire pour ce point.
- Marges mémoire suffisantes sur les essais, mais faibles, surtout en mode configuration.
- Avant d'en faire le défaut : écoute longue, coupures réseau, mémoire en configuration plus longue et chargée,
  comparaison avec b0f89ad, relecture.

## État final et traçabilité
Image normale da9003b5 réinstallée à 11:26 : relecture PASS, chargeur/table et configuration inchangés ; lecture en cours.
Code testé : commit 9e5803bbf32e9bfa0f0bc65b3b650021c6806447 (branche qual/rx16-sram-default). Une reconstruction depuis ce
commit, dans une copie neuve, redonne da9003b5. Construction : `SOURCE_DATE_EPOCH=$(git log -1 --format=%ct b0f89ad)`,
`RUSTFLAGS="-C force-frame-pointers --remap-path-prefix=$PWD=/src --remap-path-prefix=<cargo>=/cargo --remap-path-prefix=<toolchain esp>=/sysroot"`,
`cargo +esp build -p streambewi-esp32 --release --offline -Z build-std=core,alloc --target xtensa-esp32s3-none-elf --features board-devkitc-1`,
puis `tools/package_image.py` ; l'empreinte est celle des octets à partir de 0x50000. Image à sonde : `--no-default-features --features board-devkitc-1,qual`.

## Preuves versionnées
`traces/` : captures UART et événements (les horodatages sont ceux de réception par la capture). Adresses MAC et locales
masquées. Non versionnés : sauvegardes de flash et de configuration (identifiants Wi-Fi), historiques de démarrage, jetons.
Les écoutes et les STOP/PLAY sont des constats de l'opérateur. Le compte des 2 cycles TorontoCast : traces/toronto-events.log.
