#!/usr/bin/env python3
"""Writes the "Settings" documentation pages from the scenes of the engine.

Reads ../scenes/<name>/scene.json (the `params` list of each shipped scene) and writes
`src/content/docs/settings/*.mdx`. Generated files: do not edit them, run `python3 -I tools/gen-settings.py`
(or `make docs-settings` from the repository root of the suite) again after a scene changes.
"""
import json, re, os, sys

HERE = os.path.dirname(os.path.abspath(__file__))
SITE = os.path.dirname(HERE)
ENGINE = os.path.join(SITE, '..')
DOCS = os.path.join(SITE, 'src', 'content', 'docs')

# Settings shipped with the library, in the order of the gallery: (id, English name, French name, from a scene file?, English text, French text)
SETTINGS = [
    ('desert', 'Desert', 'Désert', True,
     'The default setting: a sunlit desert with dunes and rocks, around the model.',
     'Le décor par défaut : un désert au soleil, avec dunes et rochers, autour du modèle.'),
    ('studio', 'Photo studio', 'Studio photo', False,
     'A plain studio with soft lights, for catalogue-style pictures.',
     'Un studio uni aux lumières douces, pour des images façon catalogue.'),
    ('showroom', 'Dark showroom', 'Salon sombre', False,
     'A dark showroom with a reflective floor, to make colours stand out.',
     'Un salon sombre au sol réfléchissant, pour faire ressortir les couleurs.'),
    ('plateau', 'Film stage', 'Plateau de cinéma', False,
     'A film stage with a backdrop and studio lights.',
     'Un plateau de cinéma avec une toile de fond et des lumières de studio.'),
    ('baseplate', 'Brick baseplate', 'Plaque de base', False,
     'The model on a baseplate of studs, in a plain setting.',
     'Le modèle sur une plaque de base à tenons, dans un décor uni.'),
    ('vallee-montagneuse', 'Mountain valley', 'Vallée montagneuse', True,
     'A valley closed by mountains, with a river and mist.',
     'Une vallée fermée par des montagnes, avec une rivière et de la brume.'),
    ('desert-arctic', 'Arctic desert', 'Désert arctique', True,
     'A snowy plain under a low sun.', 'Une plaine enneigée sous un soleil bas.'),
    ('desert-toundra', 'Tundra desert', 'Désert de toundra', True,
     'A tundra: low vegetation, rocks and patches of snow.', 'Une toundra : végétation rase, rochers et plaques de neige.'),
    ('marecage', 'Swamp', 'Marécage', True,
     'A swamp with pools of water, reeds and trees.', 'Un marécage avec des mares, des roseaux et des arbres.'),
    ('jungle', 'Jungle', 'Jungle', True,
     'A dense jungle with a clearing around the model.', 'Une jungle dense avec une clairière autour du modèle.'),
    ('ocean-tropical', 'Tropical ocean', 'Océan tropical', True,
     'The open sea with islands, palm trees and clear water.', 'La pleine mer avec des îles, des palmiers et une eau claire.'),
    ('ocean-arctic', 'Arctic ocean', 'Océan arctique', True,
     'Polar sea with ice blocks and icebergs.', 'Mer polaire avec des blocs de glace et des icebergs.'),
]
TABS = [('sky', 'Sky', 'Ciel'), ('ground', 'Ground', 'Sol'), ('structure', 'Structure', 'Structure'), ('render', 'Render', 'Rendu')]


def slug(s):
    return re.sub(r'_+', '_', re.sub(r'[^a-z0-9]', '_', s.lower())).strip('_')


def tr(label, fr=False):
    return label


def num(v):
    if v is None:
        return ''
    return str(int(v)) if float(v).is_integer() else ('%g' % round(v, 3))


def esc(s):
    return s.replace('|', '\\|').replace('{', '&#123;').replace('}', '&#125;').replace('<', '&lt;')


def param_row(p, params, fr):
    t = lambda s: tr(s, fr)
    if p.get('color'):
        rng, dflt = 'colour' if not fr else 'couleur', '#%06x' % int(p['default'])
    elif p.get('options'):
        opts = [t(o) for o in p['options']]
        rng, dflt = ' · '.join(opts), t(p['options'][int(p['default'])]) if int(p['default']) < len(p['options']) else num(p['default'])
    else:
        unit = {'r': ' r', None: ''}.get(p.get('unit'), ' ' + (p.get('unit') or ''))
        rng, dflt = f"{num(p['min'])} – {num(p['max'])}{unit}", f"{num(p['default'])}{unit}"
    notes = []
    if p.get('advanced'):
        notes.append('avancé' if fr else 'advanced')
    sw = p.get('show_when')
    if sw:
        dep = next((q for q in params if q['id'] == sw['param']), None)
        if dep:
            vals = []
            for v in sw['any_of']:
                i = int(v)
                vals.append(t(dep['options'][i]) if dep.get('options') and i < len(dep['options']) else num(v))
            notes.append(('si « %s » = %s' if fr else 'when “%s” = %s') % (t(dep['label']), ' / '.join(vals)))
    if fr:
        rng, dflt = re.sub(r'(\d)\.(\d)', r'\1,\2', rng), re.sub(r'(\d)\.(\d)', r'\1,\2', dflt)
    return f"| {esc(t(p['label']))} | {esc(rng)} | {esc(dflt)} | {esc(', '.join(notes))} |"


def settings_page(sid, en, frn, text_en, text_fr, fr, order):
    scene = json.load(open(os.path.join(ENGINE, 'scenes', sid, 'scene.json')))
    params = scene.get('params', [])
    name, text = (frn, text_fr) if fr else (en, text_en)
    L = '/tessera-engine/'
    out = f'---\ntitle: "{name}"\ndescription: "{esc(text)}"\nsidebar:\n  order: {order}\n---\n\n'
    out += text + '\n\n'
    out += ((f'Ce décor propose **{len(params)} réglages** qui lui sont propres, en plus des réglages communs à tous les décors (voir [Décor]({L}viewer/panels/#décor)). '
             'Ils sont dans le panneau Décor, par onglet et par groupe, et chacun est animable dans la timeline (`params/<id>`). ')
            if fr else
            (f'This setting offers **{len(params)} settings of its own**, on top of the ones every setting has (see [the Setting panel](/tessera-studio/viewer/panels/#setting) of the Studio). '
             'They sit in the Setting panel, by tab and by group, and each one can be animated in the timeline (`params/<id>`). '))
    out += ('Les distances en **r** sont des rayons du modèle : elles suivent sa taille.\n\n' if fr else 'Distances in **r** are model radii: they follow the size of the model.\n\n')
    for tab, ten, tfr in TABS:
        ps = [p for p in params if (p.get('tab') or 'ground') == tab]
        if not ps:
            continue
        out += f'## {tfr if fr else ten}\n\n'
        groups = []
        for p in ps:
            if p.get('group') not in groups:
                groups.append(p.get('group'))
        for g in groups:
            gp = [p for p in ps if p.get('group') == g]
            if g:
                out += f'### {tr(g, fr)}\n\n'
            out += ('| Réglage | Plage | Défaut | Remarque |\n|---|---|---|---|\n' if fr else '| Setting | Range | Default | Note |\n|---|---|---|---|\n')
            out += '\n'.join(param_row(p, params, fr) for p in gp) + '\n\n'
    return out


def overview(fr):
    L = '/tessera-engine/'
    counts = {}
    for sid, *_ in SETTINGS:
        p = os.path.join(ENGINE, 'scenes', sid, 'scene.json')
        counts[sid] = len(json.load(open(p)).get('params', [])) if os.path.exists(p) else 0
    if fr:
        out = '---\ntitle: "Présentation"\ndescription: "Les décors fournis avec Tessera et les réglages de chacun."\nsidebar:\n  order: 0\n---\n\n'
        out += ('Un **décor** est l\'arrière-plan du modèle : ciel, sol, horizon, lumières et ce qui y est posé. Tessera en fournit douze, choisis dans la **galerie** du panneau Décor (voir [le panneau Décor]({L}viewer/panels/#décor)).\n\n'
                'Tous les décors partagent les mêmes réglages de base (horizon, placement, image, surface du sol, objets posés, toile de fond, plateforme, brume). Les décors naturels ajoutent des **réglages propres**, rangés par onglet **Ciel**, **Sol**, **Structure** et **Rendu** : une page par décor les liste ci-dessous.\n\n'
                '| Décor | Réglages propres | Description |\n|---|---|---|\n')
    else:
        out = '---\ntitle: "Overview"\ndescription: "The settings that come with Tessera and what each one offers."\nsidebar:\n  order: 0\n---\n\n'
        out += ('A **setting** is the background of the model: sky, ground, horizon, lights and what is placed on it. Tessera comes with twelve, picked in the **gallery** of the Setting panel (see [the Setting panel](/tessera-studio/viewer/panels/#setting) of the Studio).\n\n'
                'Every setting shares the same basic controls (horizon, placement, image, ground surface, placed props, backdrop, platform, fog). The natural settings add **settings of their own**, sorted in the **Sky**, **Ground**, **Structure** and **Render** tabs: one page per setting lists them below.\n\n'
                '| Setting | Own settings | Description |\n|---|---|---|\n')
    for sid, en, frn, scene, ten, tfr in SETTINGS:
        name = frn if fr else en
        link = f'[{name}]({L}settings/{sid}/)' if scene else name
        n = counts[sid]
        out += f'| {link} | {n if n else "—"} | {tfr if fr else ten} |\n'
    out += ('\nLes décors sans réglage propre (studio, salon, plateau, plaque de base) se règlent avec les réglages communs seulement.\n' if fr else
            '\nThe settings without any of their own (studio, showroom, film stage, baseplate) are adjusted with the common controls only.\n')
    out += ('\n## Partager un décor\n\n' if fr else '\n## Sharing a setting\n\n')
    out += (f'**Enregistrer sous…** garde vos réglages comme votre propre décor, et **Exporter…** écrit un fichier JSON que **Importer un décor…** relit : voir [Décor]({L}viewer/panels/#décor).\n' if fr else
            f'**Save as…** keeps your changes as your own setting, and **Export…** writes a JSON file that **Import a setting…** reads back: see [Setting](/tessera-studio/viewer/panels/#setting) in the Studio, and the [stage editor](/tessera-engine/settings/stage-editor/) of the viewer demo.\n')
    return out


def write(path, text, fr=False):
    if fr:
        # the French pages link to the French ones
        text = text.replace('(/tessera-engine/viewer/panels/', '(/tessera-studio/fr/viewer/panels/').replace('(/tessera-engine/settings/', '(/tessera-engine/fr/settings/')
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, 'w', encoding='utf-8').write(text)


def main():
    for fr in (False, True):
        base = os.path.join(DOCS, 'fr', 'settings') if fr else os.path.join(DOCS, 'settings')
        write(os.path.join(base, 'index.mdx'), overview(fr), fr)
        k = 1
        for sid, en, frn, scene, ten, tfr in SETTINGS:
            if scene:
                write(os.path.join(base, sid + '.mdx'), settings_page(sid, en, frn, ten, tfr, fr, k), fr)
                k += 1
    print('ok')


if __name__ == '__main__':
    sys.exit(main())
