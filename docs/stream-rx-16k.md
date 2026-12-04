# Tampon TCP de réception du flux : 16 Kio

Le tampon RX de la connexion de flux (`app/src/stream.rs`) passe de 4 096 à 16 384 octets, alloué dans le tas à chaque
connexion (+12 288 o). Ring (96 Kio, SRAM), index (1 024 trames), seuils et reprise sont inchangés.

Motif : sur une station lointaine à 320 kbit/s en TLS, 4 Kio limitaient le débit publié à environ 15,7 ko/s ; avec
16 Kio il atteint environ 40 ko/s.

## Preuves : elles portent sur la branche classique, pas sur celle-ci

Qualification matérielle : commit `9e5803bbf32e9bfa0f0bc65b3b650021c6806447` (image `da9003b5…`), branche
`qual/rx16-sram-default`. Compte rendu, protocole et traces, non recopiés ici :
<https://github.com/iobewi/streambewi/tree/89ca81bd4a5c658293fd7cb8246ffb5ff50db434/docs/qualification-rx16-sram>

**Aucune image de cette branche d'intégration n'a été flashée ni mesurée avec ce changement.**

## Chaîne audio : comparaison avec `9e5803b`

| Élément | État |
|---|---|
| `app/src/stream.rs`, `usb.rs` | mêmes instructions ; seuls diffèrent les chemins d'import et les commentaires associés |
| Fenêtre et reprise (`core/src/lib.rs` là-bas, `app/src/stream_policy.rs` ici) | même logique ; emplacement, visibilité et utilitaires de test différents |
| `fetch.rs`, `stations.rs`, `settings.rs`, `provisioning.rs`, `brightness.rs`, `logging.rs` | identiques |
| `iobewi-mp3-framer`, `iobewi-mp3-stream` | même révision `e294a5d` |
| MSC, FAT16, client HTTP, TCP, TLS (rust-mcu-libs) | sources identiques entre `876d140` et `f9a2a9a` |
| Crates tierces (esp-hal, esp-radio, smoltcp, Embassy…) | mêmes versions ; `sha2` 0.10 et `cpufeatures` 0.2 ajoutés (OTA) |

## Écarts restants avec la branche classique

| Sujet | Classique qualifiée | Intégration |
|---|---|---|
| Disposition flash | application `factory` à `0x50000` | OTA : `otadata`, `ota_0` `0x20000`, `ota_1` `0x1D0000`, `config` `0x380000` ; second étage reconstruit |
| Démarrage | produit seul | porte OTA, probation et auto-contrôle, watchdog, démarrage de maintenance (`app/src/ota.rs`, `targets/esp32/src/ota.rs`) |
| rust-mcu-libs | `876d140` | `f9a2a9a` : OTA, console, partitions, configuration, **association Wi-Fi** (choix et épinglage du point d'accès) |
| Tas principal | 80 Kio (total 155 664 o) | **68 Kio** (total 143 376 o), la région récupérée de 73 744 o étant commune |
| Pile principale réservée (image normale) | 44 072 o | 55 944 o |
| Autres | crate `streambewi-core`, recettes `tests/hardware` | module `stream_policy`, outils OTA |

Les mesures de débit, d'écoute, de STOP/PLAY et de mémoire de la branche classique ne se transposent donc pas telles quelles.

## Mémoire : à mesurer avant intégration

Seuils du projet (`ota-qualification.md`) : tas libre minimal ≥ 40 960 o en normal, ≥ 16 384 o en maintenance.

- **Maintenance :** le flux n'y est pas lancé, le tampon n'y est pas alloué.
- **Normal :** dernière mesure de cette branche, avant ce changement et avec une station `http` : 71 620 o libres. En
  retranchant 12 288 o, il resterait environ 59 300 o. **Une station `https` n'est pas couverte par ce chiffre.**
- **Référence classique** (stations `https` comprises) : minimum libre 14 420 o, sous le seuil de 40 960 o ; 8 104 o en
  mode configuration. Avec le même pic (147 560 o), le tas de cette branche (143 376 o) ne suffirait pas en mode
  configuration. L'écart avec les 71 620 o ci-dessus n'est pas expliqué : cette projection n'établit ni l'échec ni la réussite.

À faire sur banc, image `qual` : normal avec station `https` à haut débit et requêtes web ; mode configuration jusqu'au
flux actif ; maintenance OTA complète ; puis débit, écoute et STOP/PLAY sur l'image de cette branche.

## Hors périmètre

Reprise STOP/PLAY des flux VBR (inchangée), expérimentations PSRAM (branches `exp/psram-ring*`, non intégrées).
