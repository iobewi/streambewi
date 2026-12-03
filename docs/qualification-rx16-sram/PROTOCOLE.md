# Mode par défaut sans PSRAM : b0f89ad + tampon TCP RX 16 Kio

Source : b0f89ad + rx16-sram.patch (une ligne, app/src/stream.rs). Non commité, non poussé. rust-mcu-libs inchangé.

## Vérifications locales
- b0f89ad reconstruit à l'identique : 2241f01b (valide la chaîne de construction).
- Tests hôtes 221/221 (26 + 183 + 11 + 1) ; clippy hôte -D warnings propre ; rustfmt propre.
- Sections mémoire identiques à b0f89ad (normale et sonde) ; chargeur et table identiques.
- Pile principale réservée : 44 072 o (normale), 38 720 o (sonde). Ring 96 Kio et index 1 024 inchangés.

## Images (écriture à 0x50000)
| cible deliver.py | application | octets | plage effacée |
|---|---|---|---|
| sram16 | da9003b50ab34d739b20e24b4f4a0b502865b112e144ac6ba54ba61892c7c61e | 1 246 912 | [0x50000, 0x181000[ |
| sram16-qual | d9b601f30adb508a5e0d5d10c443393f77a448547483a1bc7b21b6165096a91d | 1 352 880 | [0x50000, 0x19b000[ |
| b0f89ad-qual (référence mémoire, facultative) | df92232412b2842f975a0eb46c050b89d7a1ed31fb397a49e53a0310cc3bed38 | 1 352 880 | [0x50000, 0x19b000[ |
| rollback (b0f89ad) | 2241f01b32a9335559b417efcaea743ea531b76657a091b6e81d13f4e7fc34eb | 1 246 912 | [0x50000, 0x181000[ |

Installé actuellement : PSRAM + RX16 (6be7e00a). Câblage et masse : conserver le montage qui a fonctionné.

## Essais (image sram16 ; arrêt et rapport au premier échec de 1)
1. TorontoCast 5 min : débit publié et consommé >= 40 000 o/s, aucune coupure entendue, pas de sessions MSC recommencées, REBASE.
2. TorontoCast : 5 cycles STOP 60 s / PLAY (résultat relevé tel quel).
3. France Inter : 5 min.
4. Jazz : 5 min de lecture continue (pas de STOP/PLAY).
5. Image sram16-qual : tas (min libre) et pile (marge) sur TorontoCast, changements de station, requêtes web.
6. Image sram16-qual : mode configuration (voir ci-dessous). Puis retour à sram16.

Critères mémoire proposés : aucun panic/échec d'allocation/reset ; marges relevées et présentées, l'opérateur juge.

## Mode configuration : destructif pour le Wi-Fi
Entrée : bouton BOOT maintenu 3 s (geste physique). Efface le drapeau USB et les identifiants Wi-Fi, puis redémarre sur
le point d'accès StreamBeWI-Setup. L'opérateur doit ensuite reconfigurer le Wi-Fi (http://172.23.241.1/), puis redémarrer.
En mode configuration, le flux démarre dès que le Wi-Fi station est connecté, avec le point d'accès encore actif :
AP + station + TLS + tampon 16 Kio. C'est probablement le cas le plus chargé pour le tas ; il n'a jamais été mesuré.
La partition de configuration change nécessairement pendant cet essai.
