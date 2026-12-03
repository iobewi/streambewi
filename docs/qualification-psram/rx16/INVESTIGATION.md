# Débit de réception TCP — investigation (2026-12-03). Aucune livraison.

## Mesure des 15,7 ko/s
Différence de `live=` (journal « stream: live= », période 60 s) = octets de TRAMES PUBLIÉES dans la fenêtre (`written()`),
pas les octets TCP, TLS ou HTTP. UART horodaté : (7 164 588 - 5 274 367) / 120,6 s = 15 676 o/s, sans session MSC.
Journal API ensuite : 15 756 783 environ 9 min plus tard, même pente. Octets TCP/TLS reçus : NON MESURÉS.

## Constats
- Serveur, requête exacte du firmware (PC) : HTTP/1.0 200, TLS 1.2, trames toutes à 320 kbit/s ; rafale initiale ~285 ko puis ~40 ko/s.
- Enregistrements TLS : TorontoCast 7 338 / 8 383 o ; WalmRadio surtout 1 431 o.
- Tampon RX 4 096 o (`app/src/stream.rs`), TX 2 048 o ; MSS 1 460. smoltcp 0.13.1 : ACK retardé 10 ms (immédiat au-delà d'un MSS),
  mise à jour spontanée de fenêtre seulement si la fenêtre au moins double.
- Wi-Fi : PowerSaveMode::None (défaut esp-radio, non surchargé) ; rx_queue_size 5, rx_ba_win 6, AMPDU RX actif.
- Producteur : lectures d'au plus 2 048 o, pause de 1 ms par lecture (plafond > 1 Mo/s) ; aucune autre temporisation sur ce chemin.
- HTTP : TorontoCast non chunked (Raw) ; WalmRadio chunked.
- PSRAM : la même image recevait Classic à ~31 ko/s (débit du flux). Influence sur TorontoCast non exclue.
- b0f89ad : débit TorontoCast jamais mesuré (seulement « haché » à l'écoute).

## Arithmétique (pas une observation)
fenêtre / RTT (~0,09-0,105 s) : 4 096 o -> 39-46 ko/s au mieux, aucune marge sur 40 ko/s ; un seul MSS par RTT -> ~15,9 ko/s ;
4 096 o toutes les 260 ms -> 15,8 ko/s. Les deux cycles donnent le chiffre observé : indiscernables sans capture de paquets.
Au démarrage : 131 ko en 4,5 s (~29 ko/s), puis 15,8 ko/s : une limite fixe fenêtre/RTT n'explique pas seule cet écart.

## Non concluant
Fenêtre bridée à 4 096 o depuis le PC : 285 ko dans la première seconde, impossible à ce RTT -> connexion relayée, essai écarté.

## Pour trancher (sans reflasher)
Capture sur la passerelle, carte sur TorontoCast : `tcpdump -i <lan> -s 96 -w toronto.pcap host <ip-locale> and port 4450` (30 s).
Lire : fenêtre annoncée, taille des segments, délai ACK -> données, trous réguliers, retransmissions.

## Candidat
Une ligne : RX 4 096 -> 16 384. Référence reconstruite au même endroit = 77fcd7ad… (identique) ; candidat 6be7e00a…,
qual 84664de2…. Tests hôtes 221/221, clippy hôte propre. 0x0..0x50000 identiques.

## Tas
Tampon alloué par `alloc::vec!` : +12 288 o par connexion. Tas total 155 664 o. Dernier pic relevé (build antérieur, non identifié) :
125 328 sur 143 376 ; reporté sur ce tas : ~30 300 libres -> ~18 000 avec 16 Kio. 32 Kio (+28 672) : ~1 700, déconseillé.
Risque : 16 Kio contigus à trouver ; un échec d'allocation fige le produit. À mesurer avec les images qual (référence puis candidat).
