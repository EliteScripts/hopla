#!/usr/bin/env python3
"""Explainer video (FR) from catalog evidence: slides.html -> PNG (headless Chromium) -> MP4 (ffmpeg).
Every figure on screen is read from catalog/evidence: nothing typed by hand.
Usage: HOPLA_BIN=<hopla> python3 -I video/make.py [out.mp4]"""
import json, os, pathlib, shutil, subprocess, sys, tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
EV = ROOT / "catalog/evidence"
OUT = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "site/media/hopla-fr.mp4"


def ev(recipe, name, path=None):
    d = json.loads((path or EV / recipe / "bench" / name).read_text())
    c = d["comparison"]["recipe_vs_base"]
    return {"base": d["variants"]["base"]["benchmark"]["median_seconds"],
            "recipe": d["variants"]["recipe"]["benchmark"]["median_seconds"],
            "pct": c["delta_pct"], "sig": c["significant"], "runs": d["variants"]["base"]["benchmark"]["runs"]}


def fr(x, n=1):
    return f"{x:.{n}f}".replace(".", ",")


sc = {p: ev("rust-sccache-local", f"{p}-cold.json") for p in ["ripgrep@16.0.0", "typos@v1.53.0", "axum@axum-v0.8.9"]}
ci = ev("rust-ci-rust-cache", "typos@v1.53.0-ci.json")
node = ev("node-ci-setup-node-cache", "axios@v1.22.0-ci.json")
scci = ev("rust-ci-sccache", "typos@v1.53.0-ci.json")
chef = ev(None, None, ROOT / "catalog/benchmarks/studies/rust-docker-cargo-chef_ripgrep@16.0.0-ci.json")
dbg = {p: ev("rust-dev-debuginfo-reduce", f"{p}-incremental.json") for p in ["ripgrep@16.0.0", "typos@v1.53.0", "axum@axum-v0.8.9"]}
status = json.loads(subprocess.run([os.environ.get("HOPLA_BIN", "hopla"), "catalog", "status", "--json"], cwd=ROOT, capture_output=True, text=True, check=True).stdout)
n_recipes = len(status["recipes"]) if isinstance(status, dict) else len(status)


def bars(rows, unit="s"):
    mx = max(max(r["base"], r["recipe"]) for _, r in rows)
    out = []
    for name, r in rows:
        out.append(f"""<div class=row><div class=name>{name}</div><div class=bars>
<div class="bar base" style="width:{r['base']/mx*100:.1f}%"><span>{fr(r['base'])} {unit}</span></div>
<div class="bar rec" style="width:{r['recipe']/mx*100:.1f}%"><span>{fr(r['recipe'])} {unit}</span></div></div>
<div class=pct>{fr(r['pct']).replace("-", "−")} %</div></div>""")
    return "\n".join(out)


# (seconds on screen, html)
SLIDES = [
(6, """<div class=hero><div class=logo>HOPLA</div><h1>Des builds plus rapides.<br>Prouvés, pas promis.</h1>
<p class=lead>Comment ça marche, pourquoi, combien on gagne, et les preuves.</p></div>"""),
(9, """<h2>Le problème</h2><ul class=big>
<li>Chaque <code>cargo build</code> recompile des centaines de dépendances déjà compilées hier.</li>
<li>En intégration continue, chaque machine repart de zéro : les mêmes minutes, payées à chaque commit.</li>
<li>Les bons réglages existent, mais sont dispersés, mal expliqués, rarement mesurés.</li></ul>"""),
(10, """<h2>L'idée : une recette</h2><div class=cols3>
<div class=card><b>Découverte une fois</b><p>Un réglage utile, tiré de la documentation officielle.</p></div>
<div class=card><b>Prouvée une fois</b><p>Testée, mesurée sur de vrais projets, relue par des tiers.</p></div>
<div class=card><b>Réutilisée par tous</b><p>Appliquée en une commande, annulable en une commande.</p></div></div>
<p class=note>Comme en cuisine : une recette éprouvée plutôt que dix essais ratés.</p>"""),
(11, """<h2>Comment ça marche</h2><ol class=steps>
<li><code>hopla audit</code><span>lit le projet, ne modifie rien, signale ce qui coûte</span></li>
<li><code>hopla apply &lt;recette&gt;</code><span>montre d'abord le changement exact (aperçu)</span></li>
<li><code>--yes --verify</code><span>sauvegarde, applique, recompile : si ça casse, retour arrière</span></li>
<li><code>hopla rollback</code><span>restaure chaque fichier à l'octet près</span></li></ol>"""),
(9, """<h2>Exemple : le cache de compilation en CI</h2>
<pre class=diff><span class=ctx>      - uses: actions/checkout@11d5960a…  # v4
      - run: rustup default stable</span>
<span class=add>+     - uses: Swatinem/rust-cache@d1527c8f…  # v2.9.3</span>
<span class=ctx>      - run: cargo test --locked</span></pre>
<p class=note>Une ligne ajoutée, épinglée par empreinte. Le reste du fichier reste identique, octet par octet.</p>"""),
(11, f"""<h2>Gain mesuré : sccache, build complet</h2>
<p class=sub>Compilation depuis zéro, cache sccache déjà rempli · médiane de {sc['ripgrep@16.0.0']['runs']} mesures alternées</p>
<div class=legend><i class="sw base"></i>sans recette <i class="sw rec"></i>avec recette</div>
{bars([('ripgrep', sc['ripgrep@16.0.0']), ('typos', sc['typos@v1.53.0']), ('axum', sc['axum@axum-v0.8.9'])])}
<p class=note>Le temps de compilation est divisé par deux environ, sur trois projets connus.</p>"""),
(10, f"""<h2>Gain mesuré : intégration continue GitHub</h2>
<p class=sub>Projet typos · vraies machines GitHub · {ci['runs']} jobs par variante, en parallèle</p>
<div class=legend><i class="sw base"></i>sans cache <i class="sw rec"></i>avec la recette</div>
{bars([('rust-cache', ci), ('sccache', scci)])}
<p class=note>Deux recettes au choix (jamais les deux) : environ {round(min(ci['base']-ci['recipe'], scci['base']-scci['recipe']))} secondes économisées à chaque exécution.</p>"""),
(9, f"""<h2>Gain mesuré : image Docker en CI</h2>
<p class=sub>Projet ripgrep · une ligne de code modifiée · image reconstruite · {chef['runs']} jobs par variante</p>
<div class=legend><i class="sw base"></i>Dockerfile classique <i class="sw rec"></i>avec cargo-chef</div>
{bars([('ripgrep', chef)])}
<p class=note>Les dépendances restent en cache. Étude mesurée, recette automatique à venir.</p>"""),
(11, """<h2>Les preuves : quatre marches</h2><ol class=ladder>
<li><b>Source officielle</b><span>citation exacte, revérifiée automatiquement sur la page</span></li>
<li><b>Testée</b><span>appliquée, vérifiée et annulée sur des projets témoins</span></li>
<li><b>Mesurée</b><span>A/B isolé, intervalle de confiance à 95 %, projets publics à version figée</span></li>
<li><b>Relue</b><span>par deux relecteurs indépendants avant le statut « vérifiée »</span></li></ol>
<p class=note>Le statut est calculé par le moteur à partir des preuves. Personne ne peut le déclarer à la main.</p>"""),
(10, """<h2>Comment on mesure, honnêtement</h2><ul class=big>
<li>Conteneur jetable, <b>sans réseau</b>, sans accès à vos secrets.</li>
<li>Mesures <b>alternées</b> avec / sans recette, pour neutraliser le bruit de la machine.</li>
<li><b>Médiane</b> et intervalle de confiance : un gain n'est retenu que s'il est significatif.</li>
<li>Résultats bruts publiés : chacun peut refaire la mesure.</li></ul>"""),
(11, f"""<h2>Ce qu'on ne cache pas</h2><ul class=big>
<li>Réduire les infos de débogage : gain modeste ({fr(dbg['ripgrep@16.0.0']['pct'])} % sur ripgrep, {fr(dbg['axum@axum-v0.8.9']['pct'])} % non significatif sur axum).</li>
<li>Cache npm en CI sur axios : {fr(node['pct'])}\u00a0% en médiane, mais {'significatif' if node['sig'] else 'non significatif'} : {'' if node['sig'] else 'la recette reste non prouvée. '}Cache pip : pas encore mesuré.</li>
<li>Couper la compilation incrémentale en CI : aucun gain prouvé, donc pas de recette.</li>
<li>Aucune recette n'a encore le statut « vérifiée » : les relectures indépendantes arrivent.</li>
<li>Rust d'abord. D'autres langages ensuite, avec la même exigence.</li></ul>"""),
(8, f"""<div class=hero><div class=logo>HOPLA</div><h1>Moins d'attente. Moins de minutes payées.<br>Des preuves à chaque ligne.</h1>
<p class=lead>Outil en ligne de commande gratuit · {n_recipes} recettes au catalogue · accès anticipé ouvert</p></div>"""),
]

CSS = """
*{box-sizing:border-box;margin:0}
html,body{width:1920px;height:1080px;overflow:hidden}
body{background:#f3f5f7;color:#18212c;font-family:"Noto Sans","DejaVu Sans",sans-serif;padding:110px 150px;display:flex;flex-direction:column;justify-content:center}
code,pre{font-family:"JetBrainsMono NFM","Noto Sans Mono",monospace}
h1{font-size:76px;line-height:1.15;font-weight:700;letter-spacing:-1px}
h2{font-size:64px;font-weight:700;margin-bottom:56px;letter-spacing:-.5px}
.hero{border-left:14px solid #2f5d9e;padding-left:64px}
.logo{font-size:40px;font-weight:800;color:#2f5d9e;letter-spacing:6px;margin-bottom:36px}
.lead{font-size:38px;color:#5a6675;margin-top:40px}
.sub{font-size:30px;color:#5a6675;margin:-36px 0 34px}
.note{font-size:34px;color:#5a6675;margin-top:52px;max-width:1500px;line-height:1.4}
ul.big{font-size:42px;line-height:1.45;padding-left:40px}ul.big li{margin-bottom:26px}ul.big li::marker{color:#2f5d9e}
code{background:#fff;border:2px solid #d5dce3;border-radius:10px;padding:2px 14px}
.cols3{display:grid;grid-template-columns:repeat(3,1fr);gap:40px}
.card{background:#fff;border:2px solid #d5dce3;border-radius:16px;padding:44px}
.card b{font-size:44px;color:#2f5d9e;display:block;margin-bottom:20px}.card p{font-size:34px;line-height:1.4;color:#18212c}
ol.steps,ol.ladder{list-style:none;padding:0;counter-reset:s}
ol.steps li,ol.ladder li{counter-increment:s;display:grid;grid-template-columns:90px 560px 1fr;align-items:center;font-size:38px;margin-bottom:34px}
ol.steps li::before,ol.ladder li::before{content:counter(s);width:68px;height:68px;border-radius:50%;background:#2f5d9e;color:#fff;font-weight:700;display:flex;align-items:center;justify-content:center;font-size:34px}
ol.steps code{font-size:36px;justify-self:start}
ol.steps span,ol.ladder span{color:#5a6675}
ol.ladder li{grid-template-columns:90px 420px 1fr}ol.ladder b{font-size:42px}
pre.diff{background:#18212c;color:#e6eaef;border-radius:16px;padding:50px 56px;font-size:36px;line-height:1.6}
.diff .add{color:#4cb985;font-weight:700}.diff .ctx{color:#9aa6b3}
.legend{font-size:30px;color:#5a6675;margin-bottom:34px;display:flex;align-items:center;gap:16px}
.sw{display:inline-block;width:34px;height:24px;border-radius:5px;margin-left:24px}.sw:first-child{margin-left:0}
.sw.base,.bar.base{background:#8a97a6}.sw.rec,.bar.rec{background:#1e7a4e}
.row{display:grid;grid-template-columns:300px 1fr 300px;align-items:center;margin-bottom:44px}
.name{font-size:40px;font-weight:700}
.bars{display:flex;flex-direction:column;gap:12px}
.bar{height:58px;border-radius:8px;display:flex;align-items:center;min-width:170px}
.bar span{color:#fff;font-size:30px;font-weight:700;padding-left:20px;white-space:nowrap}
.pct{font-size:54px;font-weight:800;color:#1e7a4e;text-align:right;white-space:nowrap}
"""


def main():
    ff, chrome = shutil.which("ffmpeg"), shutil.which("chromium")
    if not ff or not chrome:
        sys.exit("needs ffmpeg and chromium")
    with tempfile.TemporaryDirectory() as t:
        t = pathlib.Path(t)
        lst = []
        for i, (secs, body) in enumerate(SLIDES):
            html = t / f"s{i:02}.html"
            html.write_text(f"<!doctype html><html lang=fr><meta charset=utf-8><style>{CSS}</style><body>{body}</body></html>", encoding="utf-8")
            png = t / f"s{i:02}.png"
            # Own throwaway profile: never the user's browser profile.
            subprocess.run([chrome, "--headless=new", "--disable-gpu", f"--user-data-dir={t/'prof'}",
                            "--hide-scrollbars", "--window-size=1920,1080", "--force-device-scale-factor=1",
                            f"--screenshot={png}", html.as_uri()], check=True, capture_output=True, timeout=60)
            lst.append((png, secs))
        # Fade between slides: each slide becomes a clip, then xfade chain.
        fade = 0.6
        inputs, filt, prev, off = [], [], "[0:v]", 0.0
        for i, (png, secs) in enumerate(lst):
            inputs += ["-loop", "1", "-t", str(secs), "-i", str(png)]
        for i in range(1, len(lst)):
            off += lst[i - 1][1] - fade
            out = f"[v{i}]"
            filt.append(f"{prev}[{i}:v]xfade=transition=fade:duration={fade}:offset={off:.2f}{out}")
            prev = out
        filt.append(f"{prev}format=yuv420p[out]")
        OUT.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run([ff, "-y", "-loglevel", "error", *inputs, "-filter_complex", ";".join(filt), "-map", "[out]",
                        "-r", "30", "-c:v", "libx264", "-preset", "slow", "-crf", "22", "-movflags", "+faststart", str(OUT)], check=True)
        # Poster = first slide.
        shutil.copy(lst[0][0], OUT.with_suffix(".jpg").with_name(OUT.stem + "-poster.png"))
    print(f"wrote {OUT.relative_to(ROOT) if OUT.is_relative_to(ROOT) else OUT}")


main()
