# Campagne RX16 (6be7e00a : ring 192 Kio PSRAM + RX TCP 16 Kio) — 2026-12-03, UTC

Premier essai (08:28) non exploitable : aucun montage par le Metronic ; l'opérateur a ensuite suspecté un défaut de masse
(UART/Metronic). b0f89ad réinstallé a relu, puis RX16 relivré (relecture PASS, config inchangée).

## TorontoCast, lecture continue : PASS
- Sélection 09:05:33. Relevé 09:06:36 -> 09:11:36 (300 s) : publié 40 019 o/s, consommé 40 018 o/s.
- Avance 163,1 à 163,7 ko. 1 session MSC (au retour du disque), 0 REBASE, 0 erreur réseau/TLS journalisée.
- Opérateur : son correct, aucune coupure.
- Référence 4 Kio : 15 676 o/s sans lecteur, coupures puis abandon (essai peut-être aussi affecté par la masse pour la partie lecture).

## À faire : Jazz, Classic, France Inter ; puis mémoire (image à sonde).

## Jazz (https walmradio /jazz), STOP 60 s / PLAY : 3/5
- OK cycles 1, 2, 4 ; FAIL 3, 5 (récupération 3->1->3 entre 3 et 4, hors verdict).
- Échec : REBASE sur lecture du secteur 0 (avance ~129 ko), Metronic lit ~3 s puis plus rien ; carte saine. Même signature qu'en b0f89ad (2/5) et X3 (3/5).

## Classic (https walmradio /classic), STOP 60 s / PLAY : 0/1, essais arrêtés par l'opérateur
- Cycle 1 FAIL, même signature que Jazz (REBASE secteur 0, ~3 s de lectures, puis plus rien ; carte saine).

## Décision opérateur
- Arrêt des STOP/PLAY : le défaut de reprise n'est pas changé par PSRAM + RX16.
- Acquis : débit du flux 320 kbit/s (TorontoCast) corrigé.
- Non fait : France Inter dédié (son OK constaté avant TorontoCast), mesure mémoire.

## Mémoire (image à sonde 84664de2, 09:48 -> 09:55) : TorontoCast ~3 min, Jazz, Classic, France Inter, TorontoCast, requêtes web
- Tas 155 664 o ; pic utilisé 139 256 o ; minimum libre 16 408 o (10,5 %). Pic atteint dès 09:49.
- Régions au dernier relevé : 0 (81 920) libre 2 080 ; 1 (73 744) libre 38 516.
- Pile principale : 137 064 réservés, max 33 120, marge 103 944.
- Aucun panic, échec d'allocation, reset, WARN/ERROR ni REBASE dans la capture.
- Quelques refus/expirations de /api/state pendant les requêtes simultanées (cause non établie).
- Non couvert : piles radio (dans le tas, comptées dans l'usage mais non détaillées), mode AP/configuration, pannes réseau, longue durée. Pas de mesure de référence 4 Kio.
