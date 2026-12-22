"""LiveSetup — pack « 3D Studio » : assets 3D et passes alpha, rendus en headless par Blender.

    blender --background --factory-startup --python blender/render_3d_assets.py -- [options]

Options (après « -- ») :
    --out DIR        dossier du thème (défaut : templates/overlays/studio du dépôt)
    --renders DIR    dossier des passes (défaut : blender/out)
    --no-glb         ne régénère pas studio-assets.js (passes seules)
    --passes         rend les poses des écrans : RGBA + cache alpha (voir plus bas)
    --webm           rend la boucle de 4 s à 60 i/s en WebM VP9 avec alpha (1080×1080)
    --engine NAME    eevee (défaut) ou cycles ; cycles ajoute l'ombre de contact (shadow catcher)
    --samples N      échantillons de rendu (défaut 64)
    --size N         côté des passes carrées en px (défaut 1080)

Ce que produit le script :
    <out>/studio-assets.js        module ES { version, blender, meshes, glb } : .glb en base64 lu par
                                  studio-scene.js (GLTFLoader). Le rendu temps réel (Three.js, 60 i/s)
                                  utilise ces maillages ; sans eux, il génère la même géométrie en
                                  procédural (repli déterministe, aucun réseau).
    <renders>/studio.glb          copie binaire du .glb (inspection)
    <renders>/pose_<écran>_rgba.png    passe couleur, fond transparent (alpha prémultiplié → droit à
                                       l'écriture PNG), pour une source Image d'OBS
    <renders>/pose_<écran>_alpha.png   cache alpha en niveaux de gris (compositing, filtre de masque OBS)
    <renders>/studio_emblem_loop.webm  boucle parfaite, alpha VP9 (source Média d'OBS)
    <renders>/manifest.json       liste des fichiers produits, dimensions, version de Blender, moteur

Écrans (mêmes poses que la chorégraphie de studio-scene.js à t = 3 s) :
    starting  anneaux croisés, gemme de face       (Starting Soon)
    pause     anneaux en gyroscope, lent           (Pause)
    ending    anneaux ouverts vers la caméra       (Fin)

Géométrie et matériaux : ceux de scripts/blender/studio_assets.py (une seule définition, importée
ici). Repère : pièces modélisées dans le plan XZ de Blender face à -Y ; l'export glTF (+Y en haut)
les place dans le plan XY de three.js, face à +Z. Rotations three.js (x, y, z) → Blender (x, -z, y).

Déterminisme : aucune source aléatoire ; deux exécutions avec la même version de Blender et les
mêmes options produisent les mêmes fichiers (hors métadonnées PNG).

VERIFY(Blender) : écrit pour Blender 3.6 LTS → 4.x. Lancer une fois avec la version installée et
contrôler les lignes « [LiveSetup] OK ». Points à vérifier : nom du moteur Eevee (BLENDER_EEVEE_NEXT
en 4.2+), prise en charge de `is_shadow_catcher` (Cycles), encodage WebM VP9 + RGBA par FFmpeg.
"""

import argparse
import importlib.util
import json
import math
import os
import sys

import bpy

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.normpath(os.path.join(HERE, ".."))


def load_shared():
    """Importe scripts/blender/studio_assets.py (géométrie, matériaux, export glTF)."""
    path = os.path.join(REPO, "scripts", "blender", "studio_assets.py")
    spec = importlib.util.spec_from_file_location("studio_assets", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def parse_args():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    p = argparse.ArgumentParser(prog="render_3d_assets.py")
    p.add_argument("--out", default=os.path.join(REPO, "templates", "overlays", "studio"))
    p.add_argument("--renders", default=os.path.join(HERE, "out"))
    p.add_argument("--no-glb", action="store_true")
    p.add_argument("--passes", action="store_true")
    p.add_argument("--webm", action="store_true")
    p.add_argument("--engine", choices=("eevee", "cycles"), default="eevee")
    p.add_argument("--samples", type=int, default=64)
    p.add_argument("--size", type=int, default=1080)
    return p.parse_args(argv)


# Poses des écrans : rotations three.js (radians) de studio-scene.js évaluées à t = 3 s.
T = 3.0
POSES = {
    "starting": {
        "ring_a": (0.35 + math.sin(T * 0.4) * 0.25, T * 0.35, 0.0),
        "ring_b": (-0.5 + math.cos(T * 0.33) * 0.3, T * -0.5, 0.2),
        "gem": (T * 0.4, T * 0.6, 0.0),
    },
    "pause": {
        "ring_a": (math.pi / 2 + math.sin(T * 0.3) * 0.15, T * 0.22, 0.0),
        "ring_b": (math.sin(T * 0.25) * 0.3, math.pi / 2 + T * 0.3, 0.0),
        "gem": (T * 0.4, T * 0.6, 0.0),
    },
    "ending": {
        "ring_a": (0.9 + 0.125, T * 0.1, T * 0.05),
        "ring_b": (-0.6 - 0.125, T * -0.14, 0.0),
        "gem": (T * 0.4, T * 0.6, 0.0),
    },
}
RING_C_TILT = (1.25, 0.0, 0.0)


def three_to_blender(rot):
    x, y, z = rot
    return (x, -z, y)


def choose_engine(scene, name, samples):
    engines = bpy.types.RenderSettings.bl_rna.properties["engine"].enum_items.keys()
    if name == "cycles":
        scene.render.engine = "CYCLES"
        scene.cycles.samples = samples
        scene.cycles.use_denoising = True
    else:
        scene.render.engine = next(e for e in ("BLENDER_EEVEE_NEXT", "BLENDER_EEVEE") if e in engines)
        eevee = getattr(scene, "eevee", None)
        if eevee is not None and hasattr(eevee, "taa_render_samples"):
            eevee.taa_render_samples = samples
    scene.render.film_transparent = True  # fond transparent : vraie couche alpha
    transforms = [i.identifier for i in scene.view_settings.bl_rna.properties["view_transform"].enum_items]
    # AgX (4.0+) ou Filmic (3.6) : même rendu des hautes lumières que l'ACES de three.js, à peu près
    scene.view_settings.view_transform = next((t for t in ("AgX", "Filmic") if t in transforms), "Standard")
    return scene.render.engine


def contact_shadow(scene):
    """Sol invisible qui ne garde que l'ombre portée (Cycles). Sans prise en charge : rien n'est ajouté."""
    mesh = bpy.data.meshes.new("LS_Floor")
    s = 6.0
    z = -2.62 * 1.12
    mesh.from_pydata([(-s, -s, z), (s, -s, z), (s, s, z), (-s, s, z)], [], [(0, 1, 2, 3)])
    obj = bpy.data.objects.new("LS_Floor", mesh)
    if not hasattr(obj, "is_shadow_catcher"):
        bpy.data.objects.remove(obj)
        print("[LiveSetup] ombre de contact ignorée : is_shadow_catcher indisponible")
        return None
    scene.collection.objects.link(obj)
    obj.is_shadow_catcher = True
    return obj


def frame_camera(cam, size):
    """Caméra cadrée sur l'emblème entier (orbite 2,62 u + marge) dans une image carrée."""
    cam.data.sensor_fit = "VERTICAL"
    half = 2.62 * 1.18
    cam.data.angle_y = 2 * math.atan(half / abs(cam.location.y))
    return size, size


def straight_alpha_matte(rgba_path, matte_path):
    """Écrit le canal alpha de `rgba_path` en PNG niveaux de gris (blanc = opaque)."""
    import numpy as np  # livré avec Blender

    img = bpy.data.images.load(rgba_path, check_existing=False)
    w, h = img.size
    px = np.empty(w * h * 4, dtype=np.float32)
    img.pixels.foreach_get(px)
    a = px[3::4]
    out = np.empty_like(px)
    out[0::4] = a
    out[1::4] = a
    out[2::4] = a
    out[3::4] = 1.0
    matte = bpy.data.images.new("LS_Matte", w, h, alpha=False)
    matte.pixels.foreach_set(out)
    matte.filepath_raw = matte_path
    matte.file_format = "PNG"
    matte.save()
    coverage = float(a.mean())
    bpy.data.images.remove(img)
    bpy.data.images.remove(matte)
    return coverage


def render_poses(scene, objs, renders, size, manifest):
    ring_a, ring_b, ring_c, gem = objs[:4]
    scene.render.resolution_x, scene.render.resolution_y = size, size
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    scene.render.image_settings.color_depth = "16"  # 16 bits : pas de banding dans les dégradés
    ring_c.rotation_euler = three_to_blender(RING_C_TILT)
    for name, pose in POSES.items():
        ring_a.rotation_euler = three_to_blender(pose["ring_a"])
        ring_b.rotation_euler = three_to_blender(pose["ring_b"])
        gem.rotation_euler = three_to_blender(pose["gem"])
        rgba = os.path.join(renders, f"pose_{name}_rgba.png")
        scene.render.filepath = rgba
        bpy.ops.render.render(write_still=True)
        matte = os.path.join(renders, f"pose_{name}_alpha.png")
        coverage = straight_alpha_matte(rgba, matte)
        if coverage <= 0.0 or coverage >= 1.0:
            sys.exit(f"[LiveSetup] passe {name} invalide : couverture alpha {coverage:.3f} (fond non transparent ?)")
        manifest["files"] += [
            {"file": os.path.basename(rgba), "kind": "rgba", "pose": name, "size": [size, size]},
            {"file": os.path.basename(matte), "kind": "alpha", "pose": name, "size": [size, size], "coverage": round(coverage, 4)},
        ]
        print(f"[LiveSetup] OK passe {name} : {rgba} (+ cache alpha, couverture {coverage:.1%})")


def render_loop(shared, scene, objs, renders, size, manifest):
    shared.animate(objs, 240)
    scene.frame_start, scene.frame_end = 1, 240
    scene.render.fps = 60
    scene.render.resolution_x = scene.render.resolution_y = size
    scene.render.image_settings.file_format = "FFMPEG"
    scene.render.ffmpeg.format = "WEBM"
    scene.render.ffmpeg.codec = "WEBM"
    scene.render.image_settings.color_mode = "RGBA"
    scene.render.ffmpeg.constant_rate_factor = "HIGH"
    path = os.path.join(renders, "studio_emblem_loop.webm")
    scene.render.filepath = path
    bpy.ops.render.render(animation=True)
    manifest["files"].append({"file": os.path.basename(path), "kind": "webm-alpha", "frames": 240, "fps": 60, "size": [size, size]})
    print(f"[LiveSetup] OK boucle : {path}")


def main():
    args = parse_args()
    shared = load_shared()
    out = os.path.abspath(args.out)
    renders = os.path.abspath(args.renders)
    if not os.path.isdir(out):
        sys.exit(f"[LiveSetup] dossier du thème introuvable : {out}")
    os.makedirs(renders, exist_ok=True)

    scene, objs, frame_obj = shared.build_scene()
    manifest = {"blender": ".".join(str(v) for v in bpy.app.version), "files": []}

    if not args.no_glb:
        glb = os.path.join(renders, "studio.glb")
        shared.export_glb(glb)
        with open(glb, "rb") as f:
            data = f.read()
        if data[:4] != b"glTF":
            sys.exit("[LiveSetup] export glTF invalide (en-tête « glTF » absent)")
        module = shared.write_module(out, data, [o.name for o in objs])
        manifest["files"].append({"file": "studio.glb", "kind": "glb", "bytes": len(data)})
        print(f"[LiveSetup] OK glb : {len(objs)} maillages, {len(data) // 1024} Ko → {module}")

    if args.passes or args.webm:
        frame_obj.hide_render = True  # le biseau webcam ne fait pas partie de l'emblème
        manifest["engine"] = choose_engine(scene, args.engine, args.samples)
        if args.engine == "cycles":
            contact_shadow(scene)
        frame_camera(scene.camera, args.size)
        if args.passes:
            render_poses(scene, objs, renders, args.size, manifest)
        if args.webm:
            render_loop(shared, scene, objs, renders, args.size, manifest)

    with open(os.path.join(renders, "manifest.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(manifest, f, ensure_ascii=False, indent=2)
    print(f"[LiveSetup] OK manifeste : {len(manifest['files'])} fichier(s) dans {renders}")


if __name__ == "__main__":
    main()
