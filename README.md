# QuickLingo

Translates words and passages anywhere on the screen, for Windows, written in Rust. Hold
two keys and point at a word, and what it means appears right beside it.

QuickLingo looks at the picture on the screen. So it works everywhere: on websites, in
PDFs, in games, on photos, and on the subtitles of a movie.

Everything happens on your own computer. There is no account, and nothing you read is
ever sent anywhere.

## Using it

| To do this | Do this |
| --- | --- |
| Look up a word | Hold `Alt+Q` and point at it. Move on to other words while you hold the keys. |
| Translate a passage | Press `Alt+W`, then drag over the text |
| Translate a whole paragraph | Press `Alt+W`, then click it |
| Add another piece to the passage | Drag over it, or click it, as often as you like |
| Remove a piece | Click it |
| Copy the translation | `Ctrl+C` |
| Close the passage | `Esc`, a right click, or `Alt+W` again |

Other keys, the language to translate into, and starting with Windows can be chosen in
the window. Closing the window keeps QuickLingo running. Its icon beside the clock opens
it again.

### Words

A word is translated with the text around it. "Bank" is something else beside a river than
in a letter about money. If it belongs to an idiom, you get the meaning of the whole
idiom, even if its parts are not next to each other.

Below that stands the translation of the words around it, with the meaning marked in
yellow. To read the whole text, translate it as a passage.

The light translator shows its first guess in gray. The meaning turns black when it is
checked, which can take a few seconds on a slow computer.

### Passages

The screen stands still while you choose, so there is no need to stop a movie. A sentence
that is spread over the screen, such as in two columns or two speech bubbles, can be
chosen piece by piece. All pieces are translated together, in the order in which you
choose them.

## The first start

There are two translators to choose from. QuickLingo suggests the one that suits your
computer, and you can change it in the window at any time.

| | Best | Light |
| --- | --- | --- |
| Download, only once | 5.2 GB | 1.4 GB |
| Made for | A graphics card with 8 GB of memory | Most other computers |
| Memory it takes without a graphics card | 9 GB | 2.5 GB |
| Idioms | Knows most of them | Misses some, and is wrong a bit more often |

After the download, it works without internet. Everything is in the folder
`%LOCALAPPDATA%\QuickLingo`. Delete it to get the space back. If you changed the
translator, the other one is still there: `translate.gguf` is Best, and
`translate-light.gguf` is Light.

It needs Windows 10 version 2004 or newer. While nobody uses QuickLingo for 15 minutes, it
gives the memory back, and the next answer takes a few seconds longer.

## Good to know

- It reads English, Chinese, Japanese, Korean, Russian and other languages with Cyrillic
  letters, and most languages with Latin letters. Text from top to bottom works too.
- In Vietnamese, some letters with two accents are not recognized.
- It cannot read Arabic, Hebrew, Thai, Hindi and Greek, but it can translate into them.
- Movies from services that protect them, such as Netflix, can be black for QuickLingo.
- The cards with translations do not show up in screenshots and recordings. Otherwise
  QuickLingo would read its own words.
- Translations are made by a language model. They are good, but not always right.

## Building

Needs [Rust](https://rustup.rs) with the Visual Studio C++ build tools.

    cargo run --release

The finished program is the single file `target\release\quicklingo.exe`. It can be copied
anywhere.

## Tests

    cargo test

These tests draw the cards and drive the real window contents off screen. Set
`QUICKLINGO_SHOTS` to an existing folder to save screenshots.

Other tests run only when asked for. The first ones read and translate pictures with the
best translator, and the next ones ask the light one. After that, the real screen, mouse
and keyboard are used, so do not touch anything while that runs. The last one downloads
everything but the translators:

    cargo test --release --test engine -- --ignored --nocapture
    cargo test --release --test light -- --ignored --nocapture
    cargo test --release --test live -- --ignored --nocapture
    cargo test --release --test download -- --ignored --nocapture

## Code

From the keys to the card:

1. `desk.rs` hears that the keys are pressed.
2. `look.rs` or `pick.rs` takes a picture of the screen.
3. `sight.rs` finds the text in it, and reads the part that matters.
4. `passage.rs` puts the lines together, and finds the word and its sentence.
5. `translator.rs` asks the language model.
6. `bubble.rs` shows the answer.

| File | Job |
| --- | --- |
| `desk.rs` | Everything outside of the window: keys, cards, and the icon beside the clock |
| `look.rs` | Looking up the word under the mouse |
| `pick.rs` | Choosing a passage |
| `sight.rs` | A part of the screen with its text |
| `ocr.rs` | Finding and reading lines in a picture |
| `passage.rs` | Lines to passages, words and sentences |
| `translator.rs` | The language model, and what it is asked |
| `model.rs`, `light.rs` | The two models to choose from, and how to ask the light one |
| `bubble.rs`, `layer.rs` | The card, and the kind of window it is in |
| `paint.rs` | Drawing text and shapes |
| `screen.rs`, `picture.rs` | Screens, screenshots, and pictures in general |
| `shortcut.rs`, `tray.rs`, `system.rs` | Keys, the icon beside the clock, and help with Windows |
| `tools.rs`, `kit.rs` | What to download, and downloading it |
| `app.rs`, `theme.rs` | The window and its looks |
| `lang.rs`, `store.rs` | The languages, and saved choices |

To add a language to translate into, add it to the lists in `lang.rs` and `light.rs`.

Text is read by the models of [PP-OCR](https://github.com/PaddlePaddle/PaddleOCR), which
are run by [RTen](https://crates.io/crates/rten). It is translated by
Hy-MT3 ([Best](https://huggingface.co/tencent/Hy-MT3-7B),
[Light](https://huggingface.co/tencent/Hy-MT3-1.8B)), which is run by
[llama.cpp](https://github.com/ggml-org/llama.cpp). The window is made with
[egui](https://crates.io/crates/egui).

## License

QuickLingo is free to use, change and share under the [MIT license](LICENSE).

The lists of letters in `assets` come from PP-OCR, which is under the Apache 2.0 license.
So are PP-OCR and Hy-MT3 themselves. llama.cpp is under the MIT license. The Visual C++
runtime, which llama.cpp needs, comes from Microsoft.

`QuickLingo.exe` also contains software, data and fonts made by others. Their licenses are
in `THIRD-PARTY-LICENSES.txt`, next to the program in every
[release](https://github.com/XxRoyxX0308/QuickLingo/releases/latest). Pass that file on
together with the program.
