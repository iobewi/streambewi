# Ring audio en PSRAM : prototype suspendu (issue #56)

Archive au 2026-12-03. **Ne pas fusionner.** Aucun développement en cours.

## Références

| Élément | Référence |
|---|---|
| Base (disposition classique) | `b0f89ad5bc46370384d5f5f58492a158a354765f` |
| Prototype PSRAM (ring 192 Kio, index 2048, prébuffer 128 Kio, avance 160 Kio) | `9ef3dd39494b92f8930a0548a8dc29c827fb4b51` (PR #57, brouillon fermé) |
| + tampon TCP RX 16 Kio (une ligne, indépendante de la PSRAM, reprise dans #54) | `61574a2a02b8e6f5120d9e3b928e551b89e0c292` |

## Images d'application essayées (SHA-256, non versionnées)

| Image | Empreinte |
|---|---|
| PSRAM | `77fcd7ada90d7604847f0fa1d1e8a7cdc7e93c4594a0c56dd477a5d8f88a81f4` |
| PSRAM + RX16 | `6be7e00ace57d50b0573a9c25bc3d55d4a4e12846d83173b4ad8474b285aadc3` |
| PSRAM + RX16 à sonde mémoire | `84664de2305de943831058c800760654688a541af66ce55654db6ebe9f6dc909` |

## Documents

- `rx16/COMPTE-RENDU.md` : synthèse à lire en premier.
- `psram/`, `rx16/` : protocole, autorisations, bilans, investigation et traces UART.

Les documents sont des instantanés datés. Certaines mentions ont été dépassées ensuite :
- le message de `61574a2` signale un disque jamais ouvert : après relivraison, montage et son ont fonctionné
  (défaut de masse suspecté, non démontré) ;
- le message de `9ef3dd3` indique une marge mémoire non mesurée : elle l'a été ensuite avec RX16 ;
- RX16 sans PSRAM a été construit et essayé ensuite (`9e5803bbf32e9bfa0f0bc65b3b650021c6806447`).

Adresses MAC et locales masquées. Non versionnés : binaires, sauvegardes de flash et de configuration (identifiants
Wi-Fi), historiques de démarrage, réponses d'API, jetons. Les écoutes et les STOP/PLAY sont des constats de l'opérateur.

## Limites

PSRAM obligatoire (la cible s'arrête sans elle), pas de repli SRAM, pas de TimeShift, disposition classique seulement,
accès PSRAM pendant les écritures flash non essayé, pas de CI sur ces branches, STOP/PLAY VBR non corrigé.
