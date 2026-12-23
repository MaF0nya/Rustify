"""Makes assets/icons.txt from Phosphor (MIT, https://phosphoricons.com): the icons of a copy that has none from Spotify.
python tools/free_icons.py drawings.tsv   (name, "", outline, "", filled, ...; a set of Phosphor in one file)"""
import pathlib, sys

rows = {r[0]: r for r in (line.rstrip("\n").split("\t") for line in open(sys.argv[1], encoding="utf-8"))}
OUTLINE, FILLED = 2, 4
ICONS = {
    "home": ("house", OUTLINE), "homefull": ("house", FILLED), "search": ("magnifyingglass", OUTLINE), "browse": ("cardsthree", OUTLINE),
    "list": ("playlist", OUTLINE), "lines": ("equalizer", OUTLINE), "play": ("play", FILLED), "pause": ("pause", FILLED), "previous": ("skipback", FILLED), "next": ("skipforward", FILLED),
    "downloaded": ("arrowcircledown", FILLED), "pencil": ("pencilsimple", OUTLINE), "plus": ("pluscircle", OUTLINE), "mix": ("sparkle", OUTLINE), "dots": ("dotsthree", OUTLINE),
    "microphone": ("microphonestage", OUTLINE), "queue": ("queue", OUTLINE), "devices": ("devices", OUTLINE), "mute": ("speakerx", OUTLINE), "volume1": ("speakernone", OUTLINE),
    "volume2": ("speakerlow", OUTLINE), "volume3": ("speakerhigh", OUTLINE), "pip": ("pictureinpicture", OUTLINE), "saved": ("checkcircle", FILLED), "clock": ("clock", OUTLINE),
    "note": ("musicnotes", OUTLINE), "person": ("user", OUTLINE), "trash": ("trash", OUTLINE), "check": ("check", OUTLINE), "cross": ("x", OUTLINE), "save": ("pluscircle", OUTLINE),
    "heart": ("heart", FILLED), "addqueue": ("queue", OUTLINE), "addto": ("plus", OUTLINE), "album": ("vinylrecord", OUTLINE), "artist": ("user", OUTLINE), "computer": ("desktop", OUTLINE),
    "phone": ("devicemobile", OUTLINE), "speaker": ("speakerhifi", OUTLINE), "folder": ("folder", OUTLINE), "shuffle": ("shuffle", OUTLINE), "repeat1": ("repeatonce", OUTLINE),
    "repeat": ("repeat", OUTLINE), "fullscreen": ("cornersout", OUTLINE), "exitfull": ("cornersin", OUTLINE), "link": ("linksimple", OUTLINE),
}
CART = "cart24\t151.909 72.923 76.465 68.262\tw\tM151.909 72.923v6.5h10.097l8.663 44.567h48.968v-6.5h-43.61l-1.2-6.172h42.974l10.35-33.91h-59.915l-.872-4.485H151.91zm17.59 10.984h49.867l-6.393 20.91h-39.409l-4.064-20.91zm5.626 44.11a6.5 6.5 0 0 0-6.5 6.5 6.5 6.5 0 0 0 6.5 6.501 6.5 6.5 0 0 0 6.5-6.5 6.5 6.5 0 0 0-6.5-6.5zm38.274 0a6.5 6.5 0 0 0-6.5 6.5 6.5 6.5 0 0 0 6.5 6.501 6.5 6.5 0 0 0 6.5-6.5 6.5 6.5 0 0 0-6.5-6.5z"  # Spicetify Marketplace (MIT)
lines = ["\t".join([f"{name}{size}", "16 16 224 224", "w", rows[source][kind]]) for name, (source, kind) in ICONS.items() for size in (16, 24)] + [CART]
(pathlib.Path(__file__).parent.parent / "assets/icons.txt").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
print(len(lines), "icons")
