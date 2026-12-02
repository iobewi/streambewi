# Préparation des expériences X0 et X3 — 2026-12-02

Document de préparation (archivé tel quel après la campagne). Aucune action sur le banc n'est faite ni autorisée par ce document.
Chaque étape physique demande une autorisation distincte de l'opérateur.

Ordre : X0 d'abord, sur une vraie clé USB. X3 ensuite.

## X0 — contenu Adroit lu depuis une vraie clé USB

Fichiers dans `/workspace/test-usb/`, tous issus de la même capture Adroit du 2026-12-01 (non conservée).

| Fichier | Construction | Début du fichier | Corps |
|---|---|---|---|
| **B** brut | tranche exacte de la capture | 1re trame à `main_data_begin` 481, ni Xing ni ID3 | octets Adroit d'origine |
| **C** brut + en-tête | B précédé d'une trame d'information Xing (`build_c.py`) | trame Xing à `main_data_begin` 0 (nombre de trames, octets, table de recherche), puis la 1re trame de B (481) | octets de B, identiques |
| **A** VBR conventionnel | même passage décodé puis réencodé (LAME V0) | trame Xing, puis audio à `main_data_begin` 0 | autre encodeur : octets différents |

Empreintes SHA-256 :

- A : `39961b2cd309a5b13ff2074a94f14303b6760d87f4e3150d63e7c2c7186847f1` (vérifiée)
- B : `8acd37699b6a754edd5eadb3688bcd6b8dd368c2d6e2124e43b29b5969b20bd8` (vérifiée)
- C : `cadbf4455d5934adb81a308fea8e90aa97976a1070dada74b948aa86521a3efc` (20 701 536 octets)

C est vérifié structurellement : chaîne de trames continue, trame d'information de 384 octets, B intact après elle.
Aucun décodeur n'est disponible ici : C n'a pas été décodé ni écouté.

Aucun fichier ne reproduit exactement le début d'un fichier encodé à l'origine par la station : son encodeur n'est
pas accessible. C isole l'en-tête de fichier, mais pas le réservoir de la première trame. A isole un début propre,
mais avec un autre encodage.

### Protocole

Celui de `/workspace/test-usb/README.md`, sur la même clé FAT16, un seul `RADIO.MP3` à la fois, compteur noté à chaque
reprise. Par fichier : démarrage à froid, puis 5 cycles « lecture audible 30 s, STOP, 60 s, un seul PLAY », étendus à
10 si le résultat est partagé. Ordre proposé : B, C, A. A a déjà fait l'objet d'un essai partiel le 2026-12-01
(démarrage à froid et 2 cycles réussis, série interrompue) : le refaire en entier pour une comparaison dans les mêmes
conditions.

### Lecture des résultats

Les trois fichiers diffèrent par plus d'un facteur : leurs écarts orientent la suite, ils ne désignent pas une cause.

- **C réussit là où B échoue** : le début du fichier compte à l'ouverture. La trame Xing change aussi le contexte qui
  précède la première trame audio. Ce résultat ne démontre donc pas un besoin de métadonnées Xing en particulier.
- **A réussit là où B et C échouent** : un début propre, ou l'encodage, compte. Les deux ne sont pas séparés.
- **Les trois échouent** : le problème n'est pas propre au début du fichier. Il ne peut pas être attribué directement au
  débit ni au format VBR.
- **Les trois réussissent** : le contenu seul n'explique pas les refus ; la présentation par StreamBeWI reste en cause.

Un échec sur B seul ne démontre pas une incompatibilité générale avec le VBR.

## X3 — candidat historique `7ec47f4` en CBR et en VBR

Objectif : établir une référence matérielle reproductible du candidat `7ec47f4` avant la migration vers le nouveau
rolling. Il ne s'agit pas de redémontrer l'influence du flux CBR 128 kbit/s, déjà signalée.

### Images, copiées dans `firmware/` et vérifiées

| | Nominale (retenue) | Instrumentée (option) |
|---|---|---|
| Source | `7ec47f44b332df2f2d272f63ea0d95458e19ce5a`, `board-devkitc-1` | `5d5e390676a4363ab6959885d621bd9422c42657`, `usb-debug,msc-trace,board-devkitc-1` |
| Application à `0x50000` | `f0c52667833c013b021ec2021a1f03104d841ee7df35ad2de933a38fa0ca77ec`, 1 241 632 octets | `005b2a99141c4b7e1506b8ed10f017e012f084c3676cf2afcaa745d899c1ed26`, 1 281 088 octets |
| Fin d'effacement | `0x180000` | `0x189000` |
| Réserve de pile | 48 496 octets | 39 936 octets |

Les deux empreintes sont celles du dossier du candidat 3 et de la livraison de #49. Seule l'application est copiée :
l'image complète ne doit pas être écrite, sa zone de configuration est vierge.

L'image nominale donne le résultat audible demandé. Elle ne journalise pas les READ(10) : un échec ne sera pas
localisé dans la séquence d'ouverture. L'instrumentée est celle des 23/23 ouvertures poursuivies de #47 ; elle
servirait seulement si une localisation devient nécessaire, avec un autre budget de pile.

### Préconditions

- Carte `board_1`, partitionnement classique. Dernière application livrée connue : `5b76bf6e` (non relue depuis).
- Autorisation de flash et nouveau jeton : fournis séparément par l'opérateur.
- Livraison comme pour #49 : lecture et vérification de l'application installée, écriture de l'application seule à
  `0x50000`, relecture de l'application (empreinte `f0c52667…`), chargeur, table et configuration vérifiés inchangés avant et
  après, un seul redémarrage.
- La configuration actuelle a été écrite par des images plus récentes de la même lignée classique ; `7ec47f4` a lui-même
  ajouté et lu la station Adroit pendant #49. À confirmer à l'API après le démarrage.
- Stations : 1 « Mon petit France Inter » (CBR 128 kbit/s, HTTP) et 3 Adroit Jazz Underground (VBR, HTTPS).
  Relever la configuration avant tout changement et la restaurer à la fin.

### Recette

Pour chaque station, dans l'ordre CBR puis Adroit :

1. 5 cycles « lecture audible 30 s, STOP, 60 s, un seul PLAY », critère principal : son au premier PLAY.
   Étendre à 10 cycles si le résultat est partagé.
2. 3 redémarrages, une PAUSE de 120 s, 15 minutes de lecture continue relevées pendant la série.
3. Récupérations après un échec notées à part (au plus 3 PLAY), sans changer le verdict.

Avec 5 cycles par station, seul un écart net est informatif (par exemple 5/5 contre 1/5). Publier les comptages,
même partiels.

## Points du retour d'architecture, à traiter après les résultats

Sans nouvelle boucle de conception générale : configurabilité de K dans mp3-stream, comparaison des adaptateurs
`read_at` seul et `Consumer` + `read_at`, cohérence du mapping sur relecture ancienne et arithmétique de l'ancre,
découpage de la migration en quatre étapes, `FrameJoin` conservé, réénumération non implémentée.
