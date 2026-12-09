# Complément français hors ligne du client

Le paquet communautaire fournit 63 264 cibles françaises, mais les 175 792 autres cellules de ses CSV sont
vides. Ce complément les traduit hors ligne avec le modèle NLLB déjà installé par `Tools/traduire-quetes`.

Dans l'installation de test, générer d'abord l'inventaire complet du client :

```cmd
HomeFrontier.exe --do client-inventory Localization\client-inventory.json
```

Depuis le dossier du dépôt, lancer ensuite la traduction :

```cmd
Tools\traduire-client\Traduire.cmd -Racine C:\Users\Marty\HomeFrontier
```

L'inventaire ajoute les positions absentes du paquet officiel (notamment les 133 libellés restants de la forge).
Le dossier `translations/fr` est détecté sous `Localization/client-source`. On peut fournir un autre dossier de
CSV avec `-CSV`. Le travail reprend les textes déjà enregistrés dans
`Localization/translations-fr-auto-cache.json` et écrit régulièrement le paquet
`Localization/translations-fr-auto.json`. Le launcher applique ce complément après `translations-fr.json` :
une cible officielle française reste prioritaire. Le rapport `translations-fr-auto-rapport.tsv` signale les
résultats automatiques à relire et les phrases manifestement inventées sur des noms courts.

Le script ne touche qu'aux traductions dans l'installation passée par `-Racine` ; il ne copie aucun texte
généré dans l'exécutable. Les CSV communautaires demeurent sous leur licence GPL-3.0 ; le modèle NLLB-200
600M utilisé pour les produire est soumis à CC-BY-NC 4.0.
