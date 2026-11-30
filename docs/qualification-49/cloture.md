# #49 — préparation de la clôture administrative

**Rien n'a été publié sur les issues, et aucune n'a été fermée.** Textes proposés au mainteneur.

## État

| Élément | État |
|---|---|
| Campagne | exécutée le 2026-11-30 : F01, F03, F05, F06 PASS ; F02, F04 FAIL |
| Rapport | [README.md](README.md) ; [analyse des abandons](analyse/ouvertures-abandonnees.md) |
| Banc | firmware nominal `f0c52667…77ec` sur `board_1` ; stations initiales restaurées ; sessions IDLab fermées |
| Code | aucune modification ; `main` `ea1ea94` |
| #31, #33 | ouvertes, à maintenir |

Réalisé partiellement : F02 arrêté après 4 redémarrages sur 5 ; F04 arrêté après 1 cycle sur 5.

## À faire par le mainteneur, ou sur sa demande

1. Valider le rapport.
2. Décider de l'intégration du dossier dans `main` (il n'existe que sur `qual/49-dossier` ; aucune PR ouverte).
3. **Pérenniser les preuves de #47** : au 2026-11-30, aucune branche ni aucun tag distant ne référence plus les
   commits `528859c` (dossier #47), `7ec47f4` (firmware nominal installé), `5d5e390` (image instrumentée),
   `afc8282`, `e1b6747` et `3cb948f` (caractérisation). L'API les sert encore, sans garantie de durée. Proposition :
   un tag par commit.
4. Révoquer les jetons de carte transmis pendant les campagnes.
5. Publier les commentaires ci-dessous, puis fermer #49 si la campagne et les décisions sont jugées documentées.

## Commentaire proposé pour #49

> Campagne exécutée le 2026-11-30 sur le candidat 3 nominal (`7ec47f4`, application `f0c52667…77ec`), portage
> classique du code de `main`.
> F01 PASS (5/5 redémarrages CBR). F02 FAIL (VBR : 3 reprises, puis aucun son au 4e redémarrage ; 5e non exécuté).
> F03 PASS (15 min VBR ; un détachement sur famine après la fenêtre, résorbé). F04 FAIL (1er STOP : son au 3e PLAY ;
> 4 cycles non exécutés). F05 PASS (2/2 PAUSE). F06 PASS (3 cycles).
> #31 et #33 restent ouvertes. Aucune causalité du VBR établie. Aucune correction engagée.
> Rapport, analyse et preuves : `docs/qualification-49/` (branche `qual/49-dossier`).

## Commentaire proposé pour #31

> #49 : 8 reprises audibles automatiques sur 9 redémarrages ; 1 échec (VBR) : session ouverte, au plus 4 Kio lus,
> son rétabli au PLAY par le nouvel essai à la réouverture. Le mécanisme de reprise à un offset mémorisé n'a servi
> dans aucun redémarrage ; il a été exercé deux fois, avec son confirmé, lors de changements de station.
> Issue maintenue ouverte : le symptôme s'est reproduit.

## Commentaire proposé pour #33

> #49 : 15 min de lecture VBR, 2 PAUSE et 3 allers-retours de station réussis ; un STOP n'a repris qu'au 3e PLAY,
> après deux ouvertures limitées à la zone de début, dont une après nouvel essai. Le motif historique (arrêt après
> ~8 Kio ou ~12 s) n'a pas été reproduit sous une forme établie, et le firmware nominal ne permet pas de rattacher
> les abandons observés à ce défaut. Aucune causalité du VBR établie (des refus ont aussi été observés en CBR avec
> des candidats antérieurs). Issue maintenue ouverte.
