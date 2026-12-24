# Quassel

**Reconnaissance vocale** (Speech-to-Text) pour Windows, macOS et Linux. Enregistre l’audio ou transcrit des fichiers – avec raccourci clavier, insertion directe et URL de callback optionnelle.

---

## Démarrage rapide

### 1. Compiler et lancer

```bash
npm install
npm run tauri dev
```

### 2. Premiers pas

1. Ouvrir **Paramètres** (bouton en haut à droite)
2. Choisir la **Transcription** :
   - **API distante** – un serveur Whisper API (p. ex. `http://127.0.0.1:8000`) doit être en cours d’exécution
   - **Local (whisper.cpp)** – utilise whisper.cpp directement sur votre machine
3. Démarrer l’**Enregistrement** ou choisir **Transcrire un fichier**
4. Le texte s’affiche et peut être collé (Ctrl+V) dans d’autres applications

---

## Transcription

### API distante

- Saisir l’URL du serveur (p. ex. `http://127.0.0.1:8000`)
- Point de terminaison API : `POST {api_base}/audio/transcribe`
- Attendu : `multipart/form-data` avec fichier `file`
- Paramètre optionnel : `?language=fr`
- Réponse : `{ "text": "..." }`

### Local (whisper.cpp)

1. Télécharger **whisper.cpp** depuis [GitHub](https://github.com/ggml-org/whisper.cpp) ou via **Installation complète**
2. Indiquer le **Dossier Whisper** (avec `whisper.exe` et les modèles `ggml-*.bin`)
3. Changer de modèle optionnellement (l’info-bulle ⓘ montre la comparaison : tiny = rapide, large = meilleure qualité)

**Langues prises en charge (transcription) :** Auto, Allemand, Anglais, Chinois, Espagnol, Hindi, Arabe, Portugais, Russe, Japonais, Français, Bengali, Coréen, Vietnamien, Turc, Indonésien, Thaï, Italien, Néerlandais, Polonais.

---

## Modes d’enregistrement

| Mode | Description |
|------|-------------|
| **Basculer** | Appuyer = Démarrer, appuyer à nouveau = Arrêter |
| **Appuyer pour parler** | Maintenir = Enregistrer, relâcher = Arrêter |
| **Continu** | Toutes les ~8 s un segment est créé et ajouté |

---

## Raccourci clavier

- Cliquer dans le champ du raccourci → enfoncer la combinaison de touches → détection automatique
- **Échap** annule
- Exemple : `Alt+1`, `Ctrl+Shift+C`

---

## Insertion directe

Lorsqu’activé, le texte transcrit est immédiatement copié dans le presse-papiers et collé (Ctrl+V) à la dernière position focalisée.

---

## URL de callback

Optionnel : après chaque transcription, une requête POST est envoyée à l’URL :

```json
{ "text": "Texte transcrit", "source": "quassel" }
```

---

## Prérequis

- **Node.js** et **Rust** pour le développement
- **ffmpeg** (pour la transcription locale avec MP3/M4A/OGG etc.)
- **whisper.cpp** (pour la transcription locale)
- Optionnel : **Serveur Whisper API** pour l’API distante

---

## Licence

Utilisable gratuitement, nous n’enregistrons aucune donnée. L’usage professionnel est autorisé. La revente de Quassel lui-même est interdite. Voir [LICENSE](LICENSE).
