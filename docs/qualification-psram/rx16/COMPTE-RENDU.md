# Campagne PSRAM + RX16 — board_1 (<mac>), 2026-12-03 (heures UTC)

## Objet
Partant de b0f89ad : ring audio de 192 Kio en PSRAM, puis tampon de réception TCP porté de 4 à 16 Ko.

| Image | Empreinte | Branche (sans PR) |
|---|---|---|
| b0f89ad (référence) | 2241f01b | qual/54-classic |
| PSRAM | 77fcd7ad | exp/psram-ring (9ef3dd3) |
| PSRAM + RX16 | 6be7e00a | exp/psram-ring-rx16 (61574a2) |
| PSRAM + RX16 à sonde mémoire | 84664de2 | non poussée comme image distincte |

Tests hôtes : 221/221, clippy hôte propre. Aucune CI.

## Débit sur TorontoCast (320 kbit/s, besoin 40 000 o/s)
| Image | Débit | Écoute |
|---|---|---|
| PSRAM, RX 4 Ko | 15 676 o/s (sans lecteur) | coupures, puis arrêt du lecteur |
| PSRAM + RX16 | 40 019 o/s sur 300 s | aucune coupure |

Avec RX16 : avance stable 163,1–163,7 ko, 1 session, 0 REBASE, aucune erreur réseau/TLS journalisée.

## STOP 60 s / PLAY (PSRAM + RX16)
| Station | Résultat | Référence |
|---|---|---|
| Jazz | 3/5 | b0f89ad 2/5, X3 3/5 |
| Classic | 0/1 (arrêt décidé par l'opérateur) | — |

Échecs : relecture du secteur 0, recalage (~129 ko d'avance), environ 3 s de lecture, puis plus de lectures du lecteur. Carte saine. Défaut non corrigé.

## France Inter
Son correct constaté avant le passage sur TorontoCast. Pas d'essai long dédié.

## Mémoire (image à sonde, environ 7 min)
| Mesure | Octets |
|---|---|
| Tas total | 155 664 |
| Pic utilisé | 139 256 |
| Minimum libre | 16 408 (10,5 %) |
| Pile principale : réservée / maximum | 137 064 / 33 120 |

Dernier relevé par région : 2 080 libres sur 81 920 ; 38 516 libres sur 73 744.
Scénario : TorontoCast, Jazz, Classic, France Inter, changements de station, requêtes web.
Aucun panic, échec d'allocation, reset, WARN/ERROR ni REBASE dans la capture.

## Incidents
- Premier essai RX16 : aucun montage par le lecteur. L'opérateur a ensuite suspecté un défaut de masse (UART / lecteur). Après retour à b0f89ad puis relivraison de RX16, le montage et le son fonctionnent. Cause non démontrée.
- L'essai PSRAM à 4 Ko a pu être affecté par ce défaut pour sa partie lecture.
- Une livraison interrompue par un délai de l'outil de livraison (corrigé), vérifiée ensuite par relecture.
- Une livraison refusée avant écriture (jeton IDLab non valide), relancée avec un nouveau jeton.
- API : refus ou expirations ponctuels pendant les requêtes simultanées, cause non établie.

## Non couvert
Mode point d'accès / configuration, pannes réseau, écoute de plusieurs heures, mémoire de l'image 4 Ko (pas de comparaison), RX16 sans PSRAM (non construit), mesure de débit répétée.

## Conclusion
- Débit des flux HD : corrigé sur l'essai effectué.
- Reprise STOP/PLAY sur les flux variables : inchangée.
- Mémoire : suffisante sur le scénario testé, marge étroite ; 32 Ko déconseillé.
- Avant intégration : essai de b0f89ad + RX16 sans PSRAM, écoute longue, mode configuration, relecture indépendante.

## État final (10:04 UTC)
Image RX16 nominale 6be7e00a réinstallée : relecture PASS, chargeur/table et configuration inchangés. Lecture en cours sur TorontoCast.
