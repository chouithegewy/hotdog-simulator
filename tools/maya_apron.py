# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 David Nunes-Childs
"""Author a closed, skinned work apron with drape, straps, pocket and stitching."""
import math
from pathlib import Path


def create_apron(body, arm, source: Path):
    import bpy
    from mathutils import Vector
    from mathutils.bvhtree import BVHTree

    body.data.calc_loop_triangles()
    surface = BVHTree.FromPolygons([v.co for v in body.data.vertices],
        [tuple(t.vertices) for t in body.data.loop_triangles], all_triangles=True)
    vertices, faces, uv_values, materials = [], [], [], []

    def smooth(t):
        t = max(0, min(1, t))
        return t*t*(3-2*t)

    def fitted(theta, z, folds=True):
        waist = smooth((z-0.91)/0.15)
        rx = 0.232-0.027*waist+0.012*smooth((z-1.08)/0.20)
        ry = 0.195-0.030*waist+0.026*smooth((z-1.08)/0.20)
        base = Vector((rx*math.sin(theta), ry*math.cos(theta), 0))
        direction = base.normalized()
        hit, _, _, _ = surface.ray_cast(Vector((direction.x,direction.y,z)), -direction)
        radius = max(base.length, Vector((hit.x,hit.y,0)).length+0.016 if hit is not None else 0)
        if folds:
            hanging = 1-smooth((z-0.92)/0.16)
            radius += hanging*(0.0045+0.0045*math.sin(theta*16+z*3))
            radius += 0.0015*(1+math.sin(theta*28-z*22))
        return Vector((direction.x*radius, direction.y*radius, z))

    def normal_at(point):
        return Vector((point.x,point.y,0)).normalized()

    def patch(grid, material=0, thickness=0.0015, uv_scale=(5,8)):
        rows, columns = len(grid)-1, len(grid[0])-1
        start = len(vertices)
        count = (rows+1)*(columns+1)
        for sign in (1,-1):
            for r in range(rows+1):
                for c in range(columns+1):
                    du = grid[r][min(columns,c+1)]-grid[r][max(0,c-1)]
                    dv = grid[min(rows,r+1)][c]-grid[max(0,r-1)][c]
                    normal = dv.cross(du).normalized()
                    if normal.dot(normal_at(grid[r][c])) < 0:
                        normal = -normal
                    vertices.append(grid[r][c]+normal*(sign*thickness/2))
                    uv_values.append((c/max(1,columns)*uv_scale[0],r/max(1,rows)*uv_scale[1]))
        def face(indices):
            faces.append(tuple(start+i for i in indices)); materials.append(material)
        for r in range(rows):
            for c in range(columns):
                a = r*(columns+1)+c
                quad = (a,a+columns+1,a+columns+2,a+1)
                face(quad)
                face(tuple(i+count for i in reversed(quad)))
        border = list(range(columns+1))
        border += [r*(columns+1)+columns for r in range(1,rows+1)]
        border += [rows*(columns+1)+c for c in range(columns-1,-1,-1)]
        border += [r*(columns+1) for r in range(rows-1,0,-1)]
        for a,b in zip(border,border[1:]+border[:1]):
            face((a,b,b+count,a+count))

    def tube(path, radius, material=1, sides=6):
        start = len(vertices)
        for i, p in enumerate(path):
            tangent = (path[min(len(path)-1,i+1)]-path[max(0,i-1)]).normalized()
            reference = Vector((0,0,1)) if abs(tangent.z)<0.9 else Vector((0,1,0))
            a = tangent.cross(reference).normalized()
            b = tangent.cross(a).normalized()
            for j in range(sides):
                angle = j*math.tau/sides
                vertices.append(p+radius*(a*math.cos(angle)+b*math.sin(angle)))
                uv_values.append((j/sides,i/max(1,len(path)-1)))
        for i in range(len(path)-1):
            for j in range(sides):
                a = start+i*sides+j; b = start+i*sides+(j+1)%sides
                faces.append((a,b,b+sides,a+sides)); materials.append(material)
        faces.append(tuple(start+j for j in reversed(range(sides)))); materials.append(material)
        end = start+(len(path)-1)*sides
        faces.append(tuple(end+j for j in range(sides))); materials.append(material)

    def stitched(path, spacing=0.006):
        distance, next_stitch = 0.0, 0.0
        for a,b in zip(path,path[1:]):
            length = (b-a).length
            while length>0 and next_stitch <= distance+length:
                u = max(0,min(1,(next_stitch-distance)/length))
                p = a.lerp(b,u)
                q = a.lerp(b,min(1,u+0.0035/length))
                offset = normal_at(p)*0.0018
                if (q-p).length>0.0002: tube([p+offset,q+offset],0.00045,1,5)
                next_stitch += spacing
            distance += length

    def spline(points, subdivisions=14):
        points = [Vector(p) for p in points]
        result = []
        for i in range(len(points)-1):
            a,b,c,d = points[max(0,i-1)],points[i],points[i+1],points[min(len(points)-1,i+2)]
            for j in range(subdivisions):
                u = j/subdivisions
                result.append((2*b+(-a+c)*u+(2*a-5*b+4*c-d)*u*u+(-a+3*b-3*c+d)*u*u*u)*0.5)
        return result+[points[-1]]

    def ribbon(path, width=0.024):
        grid = []
        for i,p in enumerate(path):
            tangent = (path[min(len(path)-1,i+1)]-path[max(0,i-1)]).normalized()
            across = normal_at(p).cross(tangent).normalized()
            grid.append([p+across*((c/4-0.5)*width) for c in range(5)])
        patch(grid,uv_scale=(0.4,len(path)/20))
        for c in (0,4): stitched([row[c] for row in grid])

    # The skirt wraps around the hips; the chest narrows into a curved bib.
    rows, columns = 112, 112
    garment = []
    for r in range(rows+1):
        v = r/rows
        z = 0.61+0.75*v
        limit = 1.47-(1.47-0.57)*smooth((z-1.00)/0.16)
        row = []
        for c in range(columns+1):
            theta = (2*c/columns-1)*limit
            hem = 0.007*math.cos(theta*5)*(1-smooth(v/0.18))
            row.append(fitted(theta,z+hem))
        garment.append(row)
    patch(garment)
    for path in [garment[0],garment[-1],[r[0] for r in garment],[r[-1] for r in garment]]:
        tube([p+normal_at(p)*0.001 for p in path],0.0016,0,8)
        stitched(path)

    # A real neck loop passes over the shoulders and around the nape.
    left, right = fitted(-0.45,1.35),fitted(0.45,1.35)
    neck = spline([left,(-0.095,0.12,1.40),(-0.073,0.015,1.435),
                   (-0.055,-0.065,1.438),(0,-0.080,1.438),
                   (0.055,-0.065,1.438),(0.073,0.015,1.435),
                   (0.095,0.12,1.40),right])
    ribbon(neck)

    # Waist band continues all the way around, with a tied bow and loose ends.
    belt = [fitted(i*math.tau/192,1.02,False) for i in range(193)]
    ribbon(belt,0.032)
    back = fitted(math.pi,1.02,False)
    back.y -= 0.013
    for side in (-1,1):
        loop = spline([back,back+Vector((side*0.065,-0.012,0.025)),
                       back+Vector((side*0.095,-0.010,-0.006)),
                       back+Vector((side*0.040,-0.020,-0.020)),back])
        ribbon(loop,0.019)
        tail = spline([back,back+Vector((side*0.025,-0.017,-0.07)),
                       back+Vector((side*0.036,-0.010,-0.16)),
                       back+Vector((side*0.025,-0.023,-0.22))])
        ribbon(tail,0.026)

    # Separate raised pocket, open at the top, with folded piping and stitching.
    pocket = []
    for r in range(29):
        v = r/28
        row = []
        for c in range(41):
            u = c/40
            x = (2*u-1)*0.092*(0.92+0.08*v)
            z = 0.82+0.16*v+0.009*abs(2*u-1)**8*(1-v)
            theta = math.asin(x/0.222)
            p = fitted(theta,z)
            p += normal_at(p)*(0.004+0.011*math.sin(math.pi*u)*v)
            row.append(p)
        pocket.append(row)
    patch(pocket,uv_scale=(1.8,1.6))
    for path in [pocket[0],pocket[-1],[r[0] for r in pocket],[r[-1] for r in pocket]]:
        tube(path,0.0012,0,8); stitched(path,0.005)

    # Metal adjuster is geometry, including its open centre and centre bar.
    at = neck[15]+normal_at(neck[15])*0.003
    buckle = [at+Vector((x,0,z)) for x,z in [(-0.015,-0.009),(0.015,-0.009),(0.015,0.009),(-0.015,0.009),(-0.015,-0.009)]]
    tube(buckle,0.0012,2,8)
    tube([at+Vector((-0.015,0,0)),at+Vector((0.015,0,0))],0.001,2,8)

    mesh = bpy.data.meshes.new("Tailored apron, pocket, straps, hems and thread")
    mesh.from_pydata(vertices,[],faces); mesh.update()
    apron = bpy.data.objects.new("Maya tailored cotton apron",mesh)
    bpy.context.collection.objects.link(apron)
    layer = mesh.uv_layers.new(name="UVMap")
    for polygon,mat in zip(mesh.polygons,materials):
        polygon.material_index = mat; polygon.use_smooth = True
        for loop in polygon.loop_indices: layer.data[loop].uv = uv_values[mesh.loops[loop].vertex_index]
    cloth = bpy.data.materials.new("Woven cotton canvas — 2K PBR")
    cloth.use_nodes = True
    nodes, links = cloth.node_tree.nodes,cloth.node_tree.links
    bsdf = nodes.get("Principled BSDF")
    for name, target in [("cotton","Base Color"),("cotton_roughness","Roughness")]:
        tex = nodes.new("ShaderNodeTexImage")
        tex.image = bpy.data.images.load(str(source/"prepared"/f"{name}.png"),check_existing=True)
        if name.endswith("roughness"):
            tex.image.colorspace_settings.name="Non-Color"
            split=nodes.new("ShaderNodeSeparateColor"); links.new(tex.outputs["Color"],split.inputs["Color"])
            links.new(split.outputs["Green"],bsdf.inputs[target])
        else: links.new(tex.outputs["Color"],bsdf.inputs[target])
    tex=nodes.new("ShaderNodeTexImage"); tex.image=bpy.data.images.load(str(source/"prepared/cotton_normal.png"),check_existing=True)
    tex.image.colorspace_settings.name="Non-Color"
    normal=nodes.new("ShaderNodeNormalMap"); normal.inputs["Strength"].default_value=0.45
    links.new(tex.outputs["Color"],normal.inputs["Color"]); links.new(normal.outputs["Normal"],bsdf.inputs["Normal"])
    thread=bpy.data.materials.new("Cotton seam thread"); thread.diffuse_color=(0.55,0.41,0.25,1); thread.roughness=0.95
    metal=bpy.data.materials.new("Brushed brass adjuster"); metal.diffuse_color=(0.42,0.29,0.12,1); metal.metallic=0.72; metal.roughness=0.35
    for material in (cloth,thread,metal): mesh.materials.append(material)
    anchors=[(n,arm.data.bones[n].head_local.z) for n in ("hip","spine_01","spine_02","spine_03")]
    groups={n:apron.vertex_groups.new(name=n) for n,_ in anchors}
    for i,p in enumerate(vertices):
        z=p.z
        if z<=anchors[0][1]: weights=[(anchors[0][0],1.0)]
        elif z>=anchors[-1][1]: weights=[(anchors[-1][0],1.0)]
        else:
            for (a,az),(b,bz) in zip(anchors,anchors[1:]):
                if az<=z<=bz:
                    w=smooth((z-az)/(bz-az)); weights=[(a,1-w),(b,w)]; break
        for name,weight in weights:
            if weight>0: groups[name].add([i],weight,"REPLACE")
    apron.parent=arm
    modifier=apron.modifiers.new("Apron follows Maya's torso","ARMATURE"); modifier.object=arm
    apron.shape_key_add(name="Basis")
    for name,side in [("Hem left",-1),("Hem right",1)]:
        key=apron.shape_key_add(name=name)
        for i,p in enumerate(vertices):
            hanging=(1-smooth((p.z-0.63)/0.34))
            front=max(0,p.y)/0.22
            key.data[i].co.x+=side*0.012*hanging
            key.data[i].co.y+=0.065*hanging*front
            key.data[i].co.z+=0.008*hanging
    return apron, {"apron_vertices":len(vertices),"apron_triangles":sum(len(p.vertices)-2 for p in mesh.polygons)}
