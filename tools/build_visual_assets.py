#!/usr/bin/python3
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 David Nunes-Childs
"""Build deterministic food PBR maps and jaw blend shapes from existing assets.

Run with /usr/bin/python3 (Pillow is installed for that interpreter).
The original character GLB and the user's face photograph are left intact.
"""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter
import json
import io
import math
import random
import statistics
import struct
import sys

ROOT = Path(__file__).resolve().parents[1]
SIZE = 512


def noise(cells, seed):
    rng = random.Random(seed)
    values = [[rng.randrange(256) for _ in range(cells)] for _ in range(cells)]
    image = Image.new('L', (cells + 1, cells + 1))
    image.putdata([values[y % cells][x % cells] for y in range(cells + 1) for x in range(cells + 1)])
    return image.resize((SIZE, SIZE), Image.Resampling.BICUBIC)


def clamp(value):
    return max(0, min(255, int(value)))


def image_values(image):
    return list(image.get_flattened_data() if hasattr(image, 'get_flattened_data') else image.getdata())


def build_food_maps():
    out = ROOT / 'assets/materials/food'
    out.mkdir(parents=True, exist_ok=True)
    for index, kind in enumerate(('sausage', 'crust', 'crumb')):
        large = image_values(noise(12, 300 + index))
        small = image_values(noise(100, 400 + index))
        grain = image_values(noise(400, 500 + index))
        height = Image.new('L', (SIZE, SIZE))
        height.putdata([clamp(122 + (a - 128) * .14 + (b - 128) * .13) for a, b in zip(small, grain)])
        draw = ImageDraw.Draw(height)
        rng = random.Random(810 + index)
        if kind != 'sausage':
            for _ in range(3300 if kind == 'crumb' else 600):
                x, y = rng.randrange(SIZE), rng.randrange(SIZE)
                radius = rng.uniform(.6, 3.4 if kind == 'crumb' else 1.5)
                draw.ellipse((x-radius, y-radius*.7, x+radius, y+radius*.7), fill=rng.randrange(32, 88))
        height = height.filter(ImageFilter.GaussianBlur(.4))
        heights = image_values(height)
        colors, packed = [], []
        for i, (a, b, c, h) in enumerate(zip(large, small, grain, heights)):
            if kind == 'sausage':
                variation = (a - 128) * .14 + (b - 128) * .045 + (c - 128) * .025
                colors.append((clamp(161 + variation), clamp(69 + variation * .63), clamp(43 + variation * .43)))
                roughness = clamp(145 + (a - 128) * .11 + (c - 128) * .04)
            elif kind == 'crust':
                toast = (a - 128) * .26 + (b - 128) * .11 + min(0, h - 110) * .22
                colors.append((clamp(200 + toast), clamp(133 + toast * .87), clamp(61 + toast * .52)))
                roughness = clamp(216 + (b - 128) * .08)
            else:
                pore = min(0, h - 110) * .40
                variation = (a - 128) * .07 + (b - 128) * .04 + pore
                colors.append((clamp(239 + variation), clamp(210 + variation), clamp(154 + variation * .85)))
                roughness = clamp(236 + (c - 128) * .035)
            # StandardMaterial reads roughness from green and metalness from blue.
            packed.append((255, roughness, 0))
        normals = []
        strength = .50 if kind == 'sausage' else (.65 if kind == 'crust' else 1.0)
        for y in range(SIZE):
            for x in range(SIZE):
                dx = (heights[y*SIZE+(x+1) % SIZE] - heights[y*SIZE+(x-1) % SIZE]) / 255 * strength
                dy = (heights[((y+1) % SIZE)*SIZE+x] - heights[((y-1) % SIZE)*SIZE+x]) / 255 * strength
                length = math.sqrt(dx*dx + dy*dy + 1)
                normals.append((clamp(128-dx/length*127), clamp(128+dy/length*127), clamp(128+127/length)))
        for name, pixels in [('albedo', colors), ('normal', normals), ('roughness', packed)]:
            image = Image.new('RGB', (SIZE, SIZE))
            image.putdata(pixels)
            image.save(out / f'{kind}_{name}.png', optimize=True)
    print(f'Generated nine {SIZE}px food material maps')


def build_character():
    raw = (ROOT / 'assets/giant.glb').read_bytes()
    json_length = struct.unpack_from('<I', raw, 12)[0]
    gltf = json.loads(raw[20:20+json_length])
    binary = bytearray(raw[28+json_length:])
    components = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}
    formats = {5126: 'f', 5125: 'I', 5123: 'H', 5121: 'B'}

    def read_accessor(index):
        a = gltf['accessors'][index]
        view = gltf['bufferViews'][a['bufferView']]
        count = components[a['type']]
        fmt = '<' + formats[a['componentType']] * count
        offset = view.get('byteOffset', 0) + a.get('byteOffset', 0)
        stride = view.get('byteStride', struct.calcsize(fmt))
        return [struct.unpack_from(fmt, binary, offset + i*stride) for i in range(a['count'])]

    def add_accessor(values, shape='VEC3', component=5126, target=None):
        while len(binary) % 4: binary.append(0)
        offset = len(binary)
        fmt = '<' + formats[component] * components[shape]
        for row in values: binary.extend(struct.pack(fmt, *row))
        view = {'buffer': 0, 'byteOffset': offset, 'byteLength': len(binary)-offset}
        if target: view['target'] = target
        gltf['bufferViews'].append(view)
        accessor = {'bufferView': len(gltf['bufferViews'])-1, 'componentType': component, 'count': len(values), 'type': shape}
        if component == 5126:
            accessor['min'] = [min(v[i] for v in values) for i in range(components[shape])]
            accessor['max'] = [max(v[i] for v in values) for i in range(components[shape])]
        gltf['accessors'].append(accessor)
        return len(gltf['accessors'])-1

    # OBJ and glTF use opposite texture V directions. Recover the original 468
    # face-landmark IDs so both copies of every lip vertex get identical deltas.
    obj_uv = [tuple(map(float, line.split()[1:])) for line in (ROOT/'assets/reconstructed/face.obj').read_text().splitlines() if line.startswith('vt ')]
    face = gltf['meshes'][1]['primitives'][0]
    positions = read_accessor(face['attributes']['POSITION'])
    face_uv = read_accessor(face['attributes']['TEXCOORD_0'])
    lookup = {(round(u, 6), round(1-v, 6)): i for i, (u, v) in enumerate(obj_uv)}
    ids = []
    for u, v in face_uv:
        index = lookup.get((round(u, 6), round(v, 6)))
        if index is None:
            index = min(range(len(obj_uv)), key=lambda i: (obj_uv[i][0]-u)**2 + (1-obj_uv[i][1]-v)**2)
        ids.append(index)
    landmarks = {landmark: p for landmark, p in zip(ids, positions)}
    assert len(landmarks) == 468
    # The old Delaunay surface bridged across the closed lips. Use anatomical
    # landmark connectivity, then remove the 18 triangles sealing the mouth.
    mouth_ring = {78,95,88,178,87,14,317,402,318,324,308,415,310,311,312,13,82,81,80,191}
    canonical = (ROOT/'assets/reference/mediapipe_canonical_face.obj').read_text()
    canonical_triangles = [tuple(int(part.split('/')[0])-1 for part in line.split()[1:])
                           for line in canonical.splitlines() if line.startswith('f ')]
    vertex_for_landmark = {}
    for vertex, landmark in enumerate(ids): vertex_for_landmark.setdefault(landmark, vertex)
    triangles = [triangle for triangle in canonical_triangles if not set(triangle) <= mouth_ring]
    face['indices'] = add_accessor([(vertex_for_landmark[i],) for triangle in triangles for i in triangle],
                                   'SCALAR', 5123, 34963)
    from collections import Counter
    boundaries = Counter()
    for a,b,c in triangles:
        for x,y in ((a,b),(b,c),(c,a)): boundaries[tuple(sorted((x,y)))] += 1
    assert sum(count == 1 and set(edge) <= mouth_ring for edge,count in boundaries.items()) == 20

    # Project the portrait onto the native head instead of placing a second
    # face in front of the skull. Keep separate geometry only around the lips.
    body = gltf['meshes'][0]['primitives'][0]
    body_positions = read_accessor(body['attributes']['POSITION'])
    body_normals = read_accessor(body['attributes']['NORMAL'])
    body_uv = read_accessor(body['attributes']['TEXCOORD_0'])
    body_joints = read_accessor(body['attributes']['JOINTS_0'])
    body_weights = read_accessor(body['attributes']['WEIGHTS_0'])
    body_indices = [row[0] for row in read_accessor(body['indices'])]
    head_triangles = []
    for i in range(0, len(body_indices), 3):
        tri = tuple(body_indices[i:i+3])
        vertices = [body_positions[j] for j in tri]
        if min(v[1] for v in vertices) < 1.58 or max(v[2] for v in vertices) < .025: continue
        ax,ay,_ = vertices[0]; bx,by,_ = vertices[1]; cx0,cy0,_ = vertices[2]
        determinant = (by-cy0)*(ax-cx0)+(cx0-bx)*(ay-cy0)
        if abs(determinant) < 1e-12: continue
        head_triangles.append((tri, vertices, determinant))

    def skin_at(x, y):
        best = None
        for tri, vertices, determinant in head_triangles:
            a,b,c = vertices
            wa = ((b[1]-c[1])*(x-c[0])+(c[0]-b[0])*(y-c[1]))/determinant
            wb = ((c[1]-a[1])*(x-c[0])+(a[0]-c[0])*(y-c[1]))/determinant
            wc = 1-wa-wb
            if min(wa,wb,wc) < -1e-6: continue
            bary = (wa,wb,wc)
            z = sum(w*p[2] for w,p in zip(bary,vertices))
            if best is None or z > best['z']:
                normal = tuple(sum(w*body_normals[j][k] for w,j in zip(bary,tri)) for k in range(3))
                uv = tuple(sum(w*body_uv[j][k] for w,j in zip(bary,tri)) for k in range(2))
                best = {'z':z, 'normal':normal, 'uv':uv, 'indices':tri, 'bary':bary}
        return best

    from collections import defaultdict

    def smooth(t):
        t = max(0., min(1., t))
        return t*t*(3-2*t)

    native = {i:skin_at(p[0],p[1]) for i,p in landmarks.items()}
    offset = statistics.median(landmarks[i][2]-hit['z'] for i,hit in native.items() if hit)
    def face_opacity(p):
        radius = math.sqrt((p[0]/.066)**2+((p[1]-1.720)/.096)**2)
        return smooth((1-radius)/.18)
    cx = (landmarks[78][0] + landmarks[308][0])*.5
    cy = (landmarks[13][1] + landmarks[14][1])*.5
    uv_by_id = dict(zip(ids,face_uv))
    # Project the portrait directly onto the original head's vertices. The
    # native head keeps its detailed geometry and normals; there is no face
    # panel covering its forehead, eyes, nose, or cheeks.
    uv_triangles = []
    for triangle in canonical_triangles:
        a,b,c = [landmarks[i] for i in triangle]
        determinant = (b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
        if abs(determinant)>1e-12: uv_triangles.append((triangle,a,b,c,determinant))
    def projected_uv(x,y):
        for tri,a,b,c,determinant in uv_triangles:
            wa = ((b[1]-c[1])*(x-c[0])+(c[0]-b[0])*(y-c[1]))/determinant
            wb = ((c[1]-a[1])*(x-c[0])+(a[0]-c[0])*(y-c[1]))/determinant
            wc = 1-wa-wb
            if min(wa,wb,wc)>=-1e-5:
                return tuple(sum(w*uv_by_id[i][k] for w,i in zip((wa,wb,wc),tri)) for k in range(2))
        i = min(landmarks,key=lambda i:(landmarks[i][0]-x)**2+(landmarks[i][1]-y)**2)
        return uv_by_id[i]
    projected, body_colors = [], []
    for p,n in zip(body_positions,body_normals):
        mask = face_opacity(p) if p[2]>.035 and n[2]>.05 else 0.
        projected.append(projected_uv(p[0],p[1]) if mask>0 else (0.,0.))
        body_colors.append((1.,1.,1.,mask))
    body['attributes']['TEXCOORD_1'] = add_accessor(projected,'VEC2',target=34962)
    body['attributes']['COLOR_0'] = add_accessor(body_colors,'VEC4',target=34962)
    # Only a small lip patch remains, to provide an actual opening over the
    # native scan's closed mouth. It shares the native skin UVs and projection.
    feather = {i:smooth((1-math.sqrt(((p[0]-cx)/.041)**2+((p[1]-(cy-.004))/.036)**2))/.25)
               if native[i] else 0. for i,p in landmarks.items()}
    lip_triangles = [tri for tri in triangles if any(feather[i] > 0. for i in tri)]
    face['indices'] = add_accessor([(vertex_for_landmark[i],) for tri in lip_triangles for i in tri],
                                   'SCALAR', 5123, 34963)
    assert all(landmarks[i][1] < 1.72 for tri in lip_triangles for i in tri)
    fitted = {}
    for i,p in landmarks.items():
        hit = native[i]
        z = hit['z']+.0030+feather[i]*max(0.,min(.005,p[2]-offset-hit['z'])) if hit else p[2]-offset
        fitted[i] = (p[0],p[1],z)
    positions = [fitted[i] for i in ids]
    face['attributes']['POSITION'] = add_accessor(positions, target=34962)
    face['attributes']['TEXCOORD_0'] = add_accessor([native[i]['uv'] if native[i] else (0.,0.) for i in ids], 'VEC2', target=34962)
    face['attributes']['TEXCOORD_1'] = add_accessor(face_uv,'VEC2',target=34962)
    face['attributes']['COLOR_0'] = add_accessor([(1.,1.,1.,feather[i]) for i in ids], 'VEC4', target=34962)
    # Match the original head's joint blend at the feathered boundary.
    head_joint = gltf['skins'][0]['joints'].index(34)
    joints, weights = [], []
    for i in ids:
        hit = native[i]; influences = defaultdict(float)
        if hit:
            for vertex,bary in zip(hit['indices'],hit['bary']):
                for joint,weight in zip(body_joints[vertex],body_weights[vertex]):
                    influences[joint] += weight*bary*(1-feather[i])
        influences[head_joint] += feather[i] if hit else 1.
        best = sorted(influences.items(),key=lambda item:item[1],reverse=True)[:4]
        total = sum(weight for _,weight in best)
        best += [(0,0.)]*(4-len(best))
        joints.append(tuple(joint for joint,_ in best))
        weights.append(tuple(weight/total for _,weight in best))
    face['attributes']['JOINTS_0'] = add_accessor(joints,'VEC4',5123,34962)
    face['attributes']['WEIGHTS_0'] = add_accessor(weights,'VEC4',5126,34962)

    # Read skin samples to calibrate the shader; the source photograph is not edited.
    def embedded_image(index):
        view = gltf['bufferViews'][gltf['images'][index]['bufferView']]
        start = view.get('byteOffset',0)
        return Image.open(io.BytesIO(bytes(binary[start:start+view['byteLength']]))).convert('RGB')
    portrait, atlas = embedded_image(1), embedded_image(0)
    uv_by_id = dict(zip(ids,face_uv))
    def linear_sample(image,uv):
        x = max(0,min(image.width-1,round(uv[0]*(image.width-1))))
        y = max(0,min(image.height-1,round(uv[1]*(image.height-1))))
        rgb = image.getpixel((x,y))
        return tuple((v/255/12.92 if v/255<=.04045 else ((v/255+.055)/1.055)**2.4) for v in rgb)
    samples = [4,5,195,197,9,151,8,117,118,119,346,347,348,50,280]
    ratios = [[],[],[]]
    gamma = .92
    for i in samples:
        if not native[i]: continue
        original = linear_sample(portrait,uv_by_id[i]); target = linear_sample(atlas,native[i]['uv'])
        if min(original)<.01 or max(target)<.12: continue
        for k in range(3): ratios[k].append(target[k]/max(.005,original[k]**gamma))
    gain = [max(.8,min(5.,statistics.median(channel))) for channel in ratios]
    (ROOT/'src/face_calibration.rs').write_text('// Generated skin-albedo calibration. The photograph is preserved.\n'
        +'pub const FACE_CORRECTION: [f32; 4] = ['+', '.join(f'{v:.6f}' for v in [*gain,gamma])+'];\n')
    # The skin patch now sits on the head, so open the covered native mouth
    # rather than leaving a second, closed mouth directly behind the new lips.
    kept = []
    for j in range(0,len(body_indices),3):
        tri = body_indices[j:j+3]
        points = [body_positions[k] for k in tri]
        inside = lambda p: p[2]>.065 and ((p[0]-cx)/.029)**2+((p[1]-(cy-.004))/.022)**2<1
        center = tuple(sum(p[k] for p in points)/3 for k in range(3))
        if inside(center) or all(inside(p) for p in points): continue
        kept.extend(tri)
    body['indices'] = add_accessor([(i,) for i in kept],'SCALAR',5123,34963)
    landmarks = fitted
    lip_depth = (landmarks[13][2]+landmarks[14][2])*.5
    print(f'Portrait projected onto native head; lips fitted by {offset*1000:.1f} mm; shader skin gain {gain}; native mouth cut {len(body_indices)//3-len(kept)//3} triangles')
    lower = {146,91,181,84,17,314,405,321,375,95,88,178,87,14,317,402,318,324,
             15,16,85,86,89,90,96,77,180,315,316,319,320,325,307,403,404}
    upper = {185,40,39,37,0,267,269,270,409,191,80,81,82,13,312,311,310,415,
             11,12,38,41,42,72,73,74,268,271,272,302,303,304,407,408}
    corners = {61, 291, 78, 308}
    cx = (landmarks[78][0] + landmarks[308][0])*.5
    cy = (landmarks[13][1] + landmarks[14][1])*.5

    def jaw_delta(p, landmark=None):
        x, y, z = p
        if not 1.59 < y < 1.72 or z < .055: return (0., 0., 0.)
        weight = smooth((cy+.004-y)/.020) * smooth((z-.055)/.065)
        across = smooth(1-abs((x-cx)/.040))
        if landmark in corners: weight = 0.
        elif landmark in lower: weight = .3 + .7*across
        elif landmark in upper: return (0., .0015*across, 0.)
        dy, dz = y-(cy+.025), z-.035
        angle = .30
        return (0., ((math.cos(angle)-1)*dy-math.sin(angle)*dz)*weight,
                (math.sin(angle)*dy+(math.cos(angle)-1)*dz)*weight)

    def vertex_normals(vertices, indices, weld=None):
        groups = weld if weld is not None else list(range(len(vertices)))
        accum = [[0., 0., 0.] for _ in range(max(groups)+1)]
        for i in range(0, len(indices), 3):
            ia, ib, ic = indices[i:i+3]
            a, b, c = vertices[ia], vertices[ib], vertices[ic]
            ab = [b[j]-a[j] for j in range(3)]
            ac = [c[j]-a[j] for j in range(3)]
            n = (ab[1]*ac[2]-ab[2]*ac[1], ab[2]*ac[0]-ab[0]*ac[2], ab[0]*ac[1]-ab[1]*ac[0])
            for index in (ia, ib, ic):
                for j in range(3): accum[groups[index]][j] += n[j]
        smoothed = [tuple(v/math.sqrt(sum(q*q for q in n)) for v in n) if any(n) else (0.,0.,1.) for n in accum]
        return [smoothed[group] for group in groups]

    def add_morph(mesh_index, deltas):
        mesh = gltf['meshes'][mesh_index]
        primitive = mesh['primitives'][0]
        old_positions = read_accessor(primitive['attributes']['POSITION'])
        old_normals = read_accessor(primitive['attributes']['NORMAL'])
        assert len(old_positions) == len(deltas)
        indices = [v[0] for v in read_accessor(primitive['indices'])]
        if mesh_index == 1:
            # The original reconstructed face had one flat normal per triangle.
            # Weld the repeated landmark vertices for a smooth skin surface.
            old_normals = vertex_normals(old_positions, indices, ids)
            blended = []
            for i,n in zip(ids,old_normals):
                if native[i]:
                    n = tuple(a*feather[i]+b*(1-feather[i]) for a,b in zip(n,native[i]['normal']))
                    length = math.sqrt(sum(v*v for v in n))
                    n = tuple(v/length for v in n)
                blended.append(n)
            old_normals = blended
            primitive['attributes']['NORMAL'] = add_accessor(old_normals, target=34962)
        new_positions = [tuple(p[i]+d[i] for i in range(3)) for p, d in zip(old_positions, deltas)]
        new_normals = vertex_normals(new_positions, indices, ids if mesh_index == 1 else None)
        normal_deltas = [tuple(n[i]-o[i] for i in range(3)) if mesh_index == 1 or any(d) else (0.,0.,0.)
                         for n, o, d in zip(new_normals, old_normals, deltas)]
        primitive['targets'] = [{'POSITION': add_accessor(deltas), 'NORMAL': add_accessor(normal_deltas)}]
        mesh['weights'] = [0.]
        mesh.setdefault('extras', {})['targetNames'] = ['JawOpen']

    face_deltas = []
    for p,i in zip(positions,ids):
        delta = jaw_delta(p,i)
        if native[i] and feather[i]<1:
            hit = native[i]
            native_delta = tuple(sum(w*jaw_delta(body_positions[j])[k] for w,j in zip(hit['bary'],hit['indices'])) for k in range(3))
            delta = tuple(a*feather[i]+b*(1-feather[i]) for a,b in zip(delta,native_delta))
        face_deltas.append(delta)
    add_morph(1, face_deltas)
    add_morph(0, [jaw_delta(p) for p in body_positions])
    for node in gltf['nodes']:
        if node.get('mesh') in (0, 1): node['weights'] = [0.]

    head_joint = gltf['skins'][0]['joints'].index(34)

    def material(name, color, roughness):
        gltf['materials'].append({'name': name, 'doubleSided': True, 'pbrMetallicRoughness': {
            'baseColorFactor': [*color, 1.], 'metallicFactor': 0., 'roughnessFactor': roughness}})
        return len(gltf['materials'])-1

    inside_mat = material('Mouth interior', (.012, .002, .004), .95)
    teeth_mat = material('Tooth enamel', (.70, .65, .52), .33)
    tongue_mat = material('Tongue', (.20, .025, .036), .65)

    def add_mesh(name, verts, indices, material_index, moving=False):
        normals = vertex_normals(verts, indices)
        primitive = {'attributes': {
            'POSITION': add_accessor(verts, target=34962),
            'NORMAL': add_accessor(normals, target=34962),
            'JOINTS_0': add_accessor([(head_joint, 0, 0, 0)]*len(verts), 'VEC4', 5123, 34962),
            'WEIGHTS_0': add_accessor([(1.,0.,0.,0.)]*len(verts), 'VEC4', 5126, 34962)},
            'indices': add_accessor([(i,) for i in indices], 'SCALAR', 5123, 34963), 'material': material_index}
        gltf['meshes'].append({'name': name, 'primitives': [primitive]})
        mesh_id = len(gltf['meshes'])-1
        node = {'name': name, 'mesh': mesh_id, 'skin': 0}
        if moving:
            add_morph(mesh_id, [jaw_delta(p, 14) for p in verts])
            node['weights'] = [0.]
        gltf['nodes'].append(node)
        gltf['nodes'][63]['children'].append(len(gltf['nodes'])-1)

    verts = [(cx, cy-.007, lip_depth-.024)]
    verts += [(cx+.027*math.cos(i*math.tau/40), cy-.007+.020*math.sin(i*math.tau/40), lip_depth-.024) for i in range(40)]
    indices = [n for i in range(40) for n in (0, 1+i, 1+(i+1)%40)]
    add_mesh('MouthInterior', verts, indices, inside_mat)
    for name, offset, moving in [('UpperTeeth', -.001, False), ('LowerTeeth', -.0048, True)]:
        verts, indices = [], []
        for i in range(6):
            x = cx + (i-2.5)*.0061
            z = lip_depth-.007 - abs(i-2.5)*.00045
            k = len(verts)
            verts.extend([(x-.0028, cy+offset, z), (x-.0028, cy+offset-.0038, z),
                          (x+.0028, cy+offset-.0038, z), (x+.0028, cy+offset, z)])
            indices.extend([k, k+1, k+2, k, k+2, k+3])
        add_mesh(name, verts, indices, teeth_mat, moving)
    add_mesh('Tongue', [(cx-.018,cy-.017,lip_depth-.013),(cx+.018,cy-.017,lip_depth-.013),
                       (cx+.014,cy-.010,lip_depth-.013),(cx-.014,cy-.010,lip_depth-.013)], [0,1,2,0,2,3], tongue_mat)

    # Keep photographic identity, but allow the scene lighting to shape the face.
    gltf['materials'][1]['emissiveFactor'] = [0.,0.,0.]
    gltf['materials'][1].pop('emissiveTexture',None)
    gltf['materials'][1]['alphaMode'] = 'BLEND'
    gltf['materials'][1]['pbrMetallicRoughness']['baseColorTexture'] = {'index':0}
    gltf['materials'][1]['pbrMetallicRoughness']['roughnessFactor'] = .55
    while len(binary) % 4: binary.append(0)
    gltf['buffers'][0]['byteLength'] = len(binary)
    encoded = json.dumps(gltf, separators=(',', ':')).encode()
    encoded += b' ' * (-len(encoded) % 4)
    result = struct.pack('<III', 0x46546C67, 2, 12+8+len(encoded)+8+len(binary))
    result += struct.pack('<II', len(encoded), 0x4E4F534A) + encoded
    result += struct.pack('<II', len(binary), 0x004E4942) + binary
    (ROOT/'assets/giant_expressive.glb').write_bytes(result)
    opened = [p[i]+jaw_delta(p,14)[i] for i in range(3) for p in [landmarks[14]]]
    aperture = landmarks[13][1] + jaw_delta(landmarks[13],13)[1] - opened[1]
    assert aperture > .010, aperture
    print(f'Generated expressive GLB: jaw aperture {aperture*1000:.1f} mm; {len(gltf["meshes"])} skinned meshes')


if __name__ == '__main__':
    if '--character-only' not in sys.argv: build_food_maps()
    build_character()
