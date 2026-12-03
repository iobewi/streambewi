# Autorisation opérateur — 2026-12-03 (message explicite)

J'autorise la livraison sur board_1, MAC <mac>, de l'image PSRAM 77fcd7ada90d7604847f0fa1d1e8a7cdc7e93c4594a0c56dd477a5d8f88a81f4 :
effacement et écriture de [0x50000, 0x169000[, sauvegarde, identification, relecture, vérification, redémarrage et capture UART.
Chargeur, table de partitions et configuration restent intacts. Si la PSRAM n'est pas confirmée au démarrage, j'autorise le retour à
b0f89ad (2241f01b…, plage [0x50000, 0x181000[). Pour la campagne, j'autorise les captures UART, les redémarrages et les
changements de station par l'API.
