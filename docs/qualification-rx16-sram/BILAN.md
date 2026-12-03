# Campagne sram16 (b0f89ad + RX 16 Kio, sans PSRAM, da9003b5) — 2026-12-03 UTC
Livraison : relecture PASS, chargeur/table et configuration inchangés.

1. TorontoCast 5 min : PASS. ~40 000 o/s (2,40 Mo par relevé de 60 s du firmware ; horodatages de capture irréguliers, non utilisés),
   avance 81,5–82,2 ko, 0 session recommencée, 0 REBASE/erreur. Opérateur : son ok, aucune coupure.
2. TorontoCast STOP 60 s / PLAY : 2/2 (limité à 2 cycles en accord avec l'opérateur).
3. France Inter (favori 2) ~6 min : PASS. ~16 000 o/s, avance ~81,8 ko, 0 REBASE/erreur. Opérateur : son propre.
4. Jazz ~6 min continu : traces sans REBASE ni erreur, avance 81,4–82,3 ko (une pause lecteur brève juste après la bascule). Opérateur : son ok. PASS.
5. Mémoire, image à sonde d9b601f3 (11:04–11:12, TorontoCast, Jazz, Classic, France Inter, requêtes web) :
   tas 155 664, pic 141 244, min libre 14 420 (région 0 : 156 o libres au dernier relevé) ;
   pile sonde réservée 38 720, max 33 120, marge 5 600 (image normale : réserve 44 072). 0 WARN/ERROR/panic, 1 REBASE.
6. Mode configuration (BOOT 3 s par l'opérateur, reconfiguration faite, ~11:12–11:15), AP + station + TLS TorontoCast :
   récupération OK, AP prêt, Wi-Fi repris, IP .109, flux prébufferisé. Tas : pic 147 560, min libre 8 104 (5,2 %) ;
   région 0 : 96 o libres. Pile sonde : max 29 584, marge 9 136. Aucun panic ni reset hors le redémarrage de récupération.
   WARN esp_wifi_internal_tx 12309 pendant la phase sans identifiants (cause non analysée).
7. Sortie du mode configuration par reset opérateur : mode MSC retrouvé, lecteur en lecture (TorontoCast).
