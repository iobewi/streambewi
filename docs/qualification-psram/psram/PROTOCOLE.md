# Expérience « ring 192 Kio en PSRAM » — préparation (aucune intervention sur le banc à ce stade)

Base : b0f89ad (qual/54-classic) + `experiment.patch`. Ni commit, ni PR, ni CI.

## Images
| Cible | Dossier | Octets (application) | SHA-256 application | Fin d'effacement |
|---|---|---|---|---|
| psram | `firmware/` | 1150096 | `77fcd7ada90d7604847f0fa1d1e8a7cdc7e93c4594a0c56dd477a5d8f88a81f4` | 0x169000 |
| qual | `firmware-qual/` | 1256624 | `dce9e1c1e3acdd1f87b5a7ba23270cc9b7959eb9f552f9ebe91a1166b32b0e7b` | 0x183000 |
| rollback | `firmware-rollback-b0f89ad/` | 1246912 | `2241f01b32a9335559b417efcaea743ea531b76657a091b6e81d13f4e7fc34eb` | 0x181000 |

- `psram` : image des essais. `qual` : même code, sonde mémoire et traces READ(10), pour la marge de pile réelle et le
  diagnostic. `rollback` : b0f89ad tel que livré.
- Application seule à 0x50000. Les octets 0x0..0x50000 des trois images sont identiques à ceux de l'image b0f89ad.

## Avant écriture (opérateur)
La présence d'une PSRAM sur board_1 n'est pas prouvée (le SDK IDLab ne lit pas les eFuses). Lire le marquage du module
(attendu : ESP32-S3-WROOM-1-**N16R8** ; tout suffixe R2/R8/R16 convient).

## Livraison
1. `python3 deliver.py psram`
2. Attendu au démarrage : `psram: <n> B mapped, audio ring <n> B at 0x3c…/0x3d…`, puis Wi-Fi, flux, MSC.
3. `psram: unavailable` ou ligne absente : ne pas tester ; `python3 deliver.py rollback`.

## Essais (opérateur : gestes et écoute)
| # | Station | Essai | Critère |
|---|---|---|---|
| 1 | TorontoCast (320 kbit/s) | lecture continue 5 min | son sans coupure ; noter nombre et instants des hachures |
| 2 | WalmRadio Jazz | STOP 60 s / PLAY, 5 cycles | n/5 reprises avec son |
| 3 | WalmRadio Classic | STOP 60 s / PLAY, 5 cycles | n/5 reprises avec son |
| 4 | France Inter | lecture 5 min + STOP/PLAY 5 cycles | non-régression |

- Après un échec : conserver UART et `/api/state`, ne rien corriger, consulter.
- Relever pour chaque essai : octets/s, avance (written - consumed), REBASE, instant du premier son.
- Les quatre stations doivent être dans les favoris. En ajouter modifie la configuration : autorisation distincte.
- Références disponibles sur b0f89ad : Adroit et CBR (campagne du 2026-12-02). Pour Toronto, Jazz et Classic, il n'y a que
  les observations rapportées, sans mesures de banc : un passage avec `rollback` donnerait une comparaison directe.
- Mesure mémoire : `deliver.py qual`, relever `qual-mem` (pile et tas) pendant lecture 320 kbit/s et interface web.
