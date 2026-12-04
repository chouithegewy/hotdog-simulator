# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 David Nunes-Childs
"""Bake planted steps, full-body reaches, blinks and the couple's greeting."""
import math
import maya_choreography as motion


def aliases(arm, role):
    if role=="maya": return {b.name:b.name for b in arm.data.bones}
    names={"hip":"Hips","spine_01":"Spine","spine_02":"Spine1","spine_03":"Spine2","head":"Head","neck":"Neck"}
    for side,title in (("l","Left"),("r","Right")):
        for a,b in [("upperarm","Arm"),("lowerarm","ForeArm"),("hand","Hand"),("upperleg","UpLeg"),("lowerleg","Leg"),("foot","Foot"),("upperarm_twist","ArmTwist"),("lowerarm_twist","ForeArmTwist"),("upperleg_twist","UpLegTwist")]:
            names[f"{a}_{side}"]=title+b
        for digit in ("Index","Middle","Pinky","Ring","Thumb"):
            for segment in (1,2,3): names[f"{digit.lower()}_{segment:02}_{side}"]=f"{title}Hand{digit}{segment}"
    return {a:"rig:"+b for a,b in names.items() if "rig:"+b in arm.data.bones}


def bake(arm, role, apron=None):
    import bpy
    from mathutils import Vector,Quaternion,Matrix
    amap=aliases(arm,role)
    bones=list(arm.data.bones)
    rests={b.name:b.matrix_local.copy() for b in bones}
    relatives={b.name:rests[b.parent.name].inverted()@rests[b.name] if b.parent else rests[b.name] for b in bones}
    fps=motion.FPS
    frames=round(motion.END*fps)+1
    actorposes=[]
    for frame in range(frames):
        t=frame/fps; p=motion.motion(t)
        if role=="husband":
            h=motion.husband_motion(t); p=(*p[:3],*h[:3],h[3],p[7])
        actorposes.append(p)
    def game(v): return Vector((v[0],-v[2],v[1]))
    def engine(v): return (v.x,v.z,-v.y)
    feet={s:engine(rests[amap[f"foot_{s}"]].translation) for s in ("l","r")}
    steps=motion.plan_steps(actorposes,feet)
    def mat(at,q):
        m=q.to_matrix().to_4x4();m.translation=at;return m
    def solve(a,target,l1,l2,pole):
        delta=target-a;d=max(0.01,min(delta.length,l1+l2-0.001));n=delta.normalized()
        along=(l1*l1-l2*l2+d*d)/(2*d)
        out=pole-a;out=(out-n*out.dot(n)).normalized()
        return a+n*along+out*math.sqrt(max(0,l1*l1-along*along)),a+n*d
    def grasp_rotation(side,direction,up):
        hand=rests[amap[f"hand_{side}"]]; fingertip=rests[amap[f"middle_01_{side}"]].translation
        finger=fingertip-hand.translation
        thumb=rests[amap[f"thumb_01_{side}"]].translation-hand.translation
        n=direction.normalized();q=finger.rotation_difference(n)
        a=q@thumb;a=(a-n*a.dot(n)).normalized()
        b=(up-n*up.dot(n)).normalized()
        twist=math.atan2(n.dot(a.cross(b)),a.dot(b))
        return Quaternion(n,twist)@q@hand.to_quaternion()
    ordinary={s:grasp_rotation(s,Vector((0,-0.12,-1)),Vector((-1 if s=="l" else 1,0,0))) for s in ("l","r")}
    arm.animation_data_create();arm.animation_data.action=bpy.data.actions.new("Breakfast choreography "+role)
    arm.rotation_mode="QUATERNION"
    for pb in arm.pose.bones: pb.rotation_mode="QUATERNION"
    grip_errors=[];feet_errors=[]
    for frame,p in enumerate(actorposes):
        t=frame/fps;kind,s=motion.phase(t)
        root=p[3:6];yaw=p[6]
        reach=motion.smooth((s-0.9)/3.1) if kind=="reach" else (1.0 if kind=="carry" else (1-motion.smooth((s-2.4)/1.0) if kind=="set" else 0))
        bend=reach
        if kind=="carry": bend=1-0.7*motion.smooth((s-2.2)/1)
        if kind=="set": bend=(0.3+0.5*motion.smooth(s/2.4))*(1-motion.smooth((s-2.4)/1.0))
        shake,hug,centre=motion.greeting(t)
        stepdata,walking,gait=steps[frame]
        if role=="husband": reach,bend=0.0,hug*0.12
        if kind=="greet" and role=="maya": bend=hug*0.32
        if kind=="knife" and role=="maya": bend=0.75*motion.smooth(s/1.4)
        basis={b.name:Matrix.Identity(4) for b in bones}
        hip=amap["hip"]
        rear=(0.018+0.007*math.sin(t*1.1))*(1-hug) if role=="husband" else 0.0
        shift=Vector((0.010*gait+(0.012+0.004*math.sin(t*0.9) if role=="husband" else 0),-rear,-0.095*bend-(0.075 if walking else 0)))
        basis[hip].translation=rests[hip].to_3x3().inverted()@shift
        for name,weight in [("spine_01",0.52),("spine_02",0.34),("spine_03",0.14)]:
            actual=amap[name];axis=rests[actual].to_3x3().inverted()@Vector((1,0,0))
            angle=-(0.04+0.38*bend+0.005*math.sin(t*1.8))*weight
            basis[actual]=Quaternion(axis,angle).to_matrix().to_4x4()
        head=amap["head"]
        head_axis=rests[head].to_3x3().inverted()@Vector((1,0,0))
        head_pitch=-0.23-0.06*bend if role=="maya" else 0.015*math.sin(t*0.8)
        if kind=="greet": head_pitch=-0.08 if role=="maya" else -0.10
        if kind in ("done","knife") and role=="maya": head_pitch=-0.43
        basis[head]=Quaternion(head_axis,head_pitch+0.006*math.sin(t*.9)).to_matrix().to_4x4()
        if role=="maya":
            blink=0.0
            for beat in (1.2,4.7,7.3,11.3,15.7,motion.IDLE_START+1.6,motion.CARRY_START+1.1,motion.CARRY_START+6.1,motion.COMPLETE_START+1.7):
                dt=t-beat
                if 0<=dt<0.19: blink=max(blink,motion.smooth(dt/0.065) if dt<0.065 else 1-motion.smooth((dt-0.065)/0.125))
            for suffix in ("l","r"):
                lid=f"eyelid_{suffix}"
                axis=rests[lid].to_3x3().inverted()@Vector((1,0,0))
                basis[lid]=Quaternion(axis,-0.60*blink).to_matrix().to_4x4()
                eye=f"eye_{suffix}";axis=rests[eye].to_3x3().inverted()@Vector((1,0,0))
                basis[eye]=Quaternion(axis,-0.08).to_matrix().to_4x4()
        for side in ("l","r"):
            for digit in ("thumb","index","middle","ring","pinky"):
                for section in (1,2,3):
                    name=amap.get(f"{digit}_{section:02}_{side}")
                    if name:
                        curl=0.10+reach*(0.15 if section==1 else 0.28)
                        if side=="r": curl+=shake*(0.16 if section==1 else 0.42)
                        # Flex around the anatomical transverse axis rather than twisting the digit.
                        axis=rests[name].to_3x3().inverted()@Vector((0,0,1 if side=="r" else -1))
                        basis[name]=Quaternion(axis,curl).to_matrix().to_4x4()
        initial={}
        for bone in bones:
            parent=initial[bone.parent.name] if bone.parent else Matrix.Identity(4)
            initial[bone.name]=parent@relatives[bone.name]@basis[bone.name]
        overrides={}
        for side in ("l","r"):
            sign=-1 if side=="l" else 1
            rest_hand=Vector((sign*.255,0.07,0.88))
            if walking and reach<0.2: rest_hand.y+=gait*0.045*sign
            target_world=motion.add(p[:3],motion.rotate((sign*.133,0.060,0.035),p[7]))
            target_local=game(motion.rotate(tuple(a-b for a,b in zip(target_world,root)),-yaw))
            hand=rest_hand.lerp(target_local,reach)
            hand_rotation=ordinary[side]
            if side=="r" and shake>0:
                toward=Vector((root[0]-centre[0],0,root[2]-centre[2])).normalized()
                normal=Vector((-toward.z,0,toward.x))
                wrist=motion.add(centre,(toward.x*.070+normal.x*.018,0,toward.z*.070+normal.z*.018))
                local=game(motion.rotate(tuple(a-b for a,b in zip(wrist,root)),-yaw))
                hand=hand.lerp(local,shake)
                finger=game(motion.rotate(tuple(c-r for c,r in zip(centre,root)),-yaw));finger.z=0
                q=grasp_rotation(side,finger,Vector((0,0,1)))
                hand_rotation=hand_rotation.slerp(q,shake)
            if side=="l" and hug>0:
                contact=(0.70,1.40,1.17) if role=="maya" else (0.25,1.30,1.01)
                local=game(motion.rotate(tuple(a-b for a,b in zip(contact,root)),-yaw))
                hand=hand.lerp(local,hug)
                facing=game(motion.rotate((0.20,0.0,0.12) if role=="maya" else (-0.20,0,-0.12),-yaw))
                q=grasp_rotation(side,facing,Vector((0,0,1)))
                hand_rotation=hand_rotation.slerp(q,hug)
            if kind=="knife" and role=="maya":
                a=(0.52,0.96,3.04)
                contact=a if s<2 else motion.lerp(a,(0.79,1.09,3.10),motion.smooth((s-2)/2.5)) if s<4.5 else (0.75+motion.smooth((s-4.5)/5)*0.18,1.005,3.14)
                if side=="l": contact=(0.85,1.01+motion.smooth((s-6.2)/5.8)*0.10,3.29-motion.smooth((s-6.2)/5.8)*0.12)
                local=game(motion.rotate(tuple(a-b for a,b in zip(contact,root)),-yaw))
                hand=hand.lerp(local,motion.smooth(s/2.0))
                hand_rotation=grasp_rotation(side,Vector((0,-1,-0.2)),Vector((1,0,0)))
            foot_world,foot_yaw,pitch=stepdata[side]
            foot=game(motion.rotate(tuple(a-b for a,b in zip(foot_world,root)),-yaw))
            for upper,lower,tip,target,pole in [("upperarm","lowerarm","hand",hand,Vector((sign*.55,.05,1.10))),
                ("upperleg","lowerleg","foot",foot,Vector((sign*.11,.65,.46)))]:
                u,l,end=[amap[f"{name}_{side}"] for name in (upper,lower,tip)]
                a=initial[u].translation
                length1=(rests[l].translation-rests[u].translation).length
                length2=(rests[end].translation-rests[l].translation).length
                joint,actual=solve(a,target,length1,length2,pole)
                for name,child,start,finish,base in [(u,l,a,joint,upper),(l,end,joint,actual,lower)]:
                    change=(rests[child].translation-rests[name].translation).rotation_difference(finish-start)
                    overrides[name]=mat(start,change@rests[name].to_quaternion())
                    twist=amap.get(f"{base}_twist_{side}")
                    if twist:
                        at=start+change@(rests[twist].translation-rests[name].translation)
                        overrides[twist]=mat(at,change@rests[twist].to_quaternion())
                rotation=hand_rotation if tip=="hand" else Quaternion(Vector((0,0,1)),foot_yaw-yaw)@Quaternion(Vector((1,0,0)),pitch)@rests[end].to_quaternion()
                overrides[end]=mat(actual,rotation)
                if tip=="hand" and role=="maya" and kind in ("carry","set") and reach>0.999: grip_errors.append((actual-target).length)
                if tip=="foot": feet_errors.append((actual-target).length)
        posed={}
        for bone in bones:
            parent=posed[bone.parent.name] if bone.parent else Matrix.Identity(4)
            neutral=parent@relatives[bone.name];desired=overrides.get(bone.name,neutral@basis[bone.name]);posed[bone.name]=desired
            pb=arm.pose.bones[bone.name];pb.matrix_basis=neutral.inverted()@desired
            for channel in ("location","rotation_quaternion","scale"): pb.keyframe_insert(channel,frame=frame+1)
        arm.location=game(root);arm.rotation_quaternion=Quaternion(Vector((0,0,1)),yaw)
        arm.keyframe_insert("location",frame=frame+1);arm.keyframe_insert("rotation_quaternion",frame=frame+1)
        if apron is not None:
            for name,sign in (("Hem left",-1),("Hem right",1)):
                key=apron.data.shape_keys.key_blocks[name]
                key.value=(0.45+0.45*gait*sign) if walking else 0.0
                key.keyframe_insert("value",frame=frame+1)
    if grip_errors: assert max(grip_errors)<0.025,f"Maya grip misses tray by {max(grip_errors):.3f}m"
    return {role+"_grip_error":max(grip_errors,default=0),role+"_foot_error":max(feet_errors,default=0)}
