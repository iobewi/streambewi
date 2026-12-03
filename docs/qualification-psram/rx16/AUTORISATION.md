# Autorisation opérateur — 2026-12-03 (message explicite, envoyée)

J'autorise sur board_1, MAC <mac>, la suspension de la campagne en cours et :
1. la livraison de l'image RX16 6be7e00ace57d50b0573a9c25bc3d55d4a4e12846d83173b4ad8474b285aadc3,
   effacement et écriture de [0x50000, 0x169000[ ;
2. après les essais audio, la livraison de l'image RX16 avec sonde mémoire
   84664de2305de943831058c800760654688a541af66ce55654db6ebe9f6dc909, effacement et écriture de [0x50000, 0x183000[ ;
3. si une image ne démarre pas, se fige ou échoue à la vérification, le retour à b0f89ad
   2241f01b32a9335559b417efcaea743ea531b76657a091b6e81d13f4e7fc34eb, effacement et écriture de [0x50000, 0x181000[.
Pour chaque livraison : sauvegarde, identification, relecture, vérification, redémarrage, capture UART.
Chargeur, table de partitions et configuration restent intacts.
Pour la campagne : captures UART, redémarrages, changements de station et lectures de l'API ; aucun ajout ni retrait de favori.

Ajouts de l'opérateur : 4. réinstallation de l'image RX16 nominale après les mesures mémoire si nécessaire (conditions du point 1).
Ordre : TorontoCast (débit, stabilité) ; si bon, Jazz, Classic, France Inter sur la même image ; puis mémoire sur l'image à sonde.
Si TorontoCast échoue : arrêter la campagne et présenter les résultats. Aucune autre modification de code, ni PR, ni CI.

2026-12-03 08:36:43 — demande opérateur : « relivre l ancien firmware » : retour à b0f89ad (2241f01b…, [0x50000, 0x181000[).

2026-12-03 08:53:58 — opérateur : b0f89ad refonctionne ; défaut de masse suspecté (UART/Metronic). « relivre la version RX16 pour test direct » : image 6be7e00a, [0x50000, 0x169000[.

2026-12-03 09:39:49 — opérateur : « lance la mesure mémoire » : image à sonde 84664de2, [0x50000, 0x183000[ (point 2 de l autorisation).

2026-12-03 09:55:59 — après mesure mémoire : réinstallation RX16 nominale 6be7e00a, [0x50000, 0x169000[ (point 4).
