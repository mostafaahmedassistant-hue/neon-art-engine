import os,sys
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import numpy as np
from wardrobe import garment_layers,render_fitted,_parts,_alpha,_rot
ENG=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
def main():
    for model,outfit in [('blue-duelist','hoodie'),('red-duelist','jacket'),
                         ('sheet05-06-average-man','robe'),('sheet04-06-curvy-woman','hoodie')]:
        layers,meta,canvas,imgs=garment_layers(ENG,model,outfit,(200,40,60),(80,20,40),(255,210,80))
        assert 'garment_torso' in layers
        assert any(k.startswith('sleeve_upper_arm') for k in layers), layers.keys()
        g=np.array(layers['garment_torso'])[...,3]>40
        torso=_alpha(imgs['torso'])
        cover=(g&torso).sum()/max(1,torso.sum())
        assert cover>0.55,(model,cover)  # garment actually on torso, not beside it
        # recolor: same outfit, different primary -> different garment color
        l2,_,_,_=garment_layers(ENG,model,outfit,(20,180,90),(80,20,40),(255,210,80))
        a=np.array(layers['garment_torso']).astype(int); b=np.array(l2['garment_torso']).astype(int)
        assert abs(a[...,0].mean()-b[...,0].mean())>5
    # sleeve follows arm rotation about shoulder pivot
    layers,meta,canvas,imgs=garment_layers(ENG,'sheet05-06-average-man','hoodie',(200,40,60),(80,20,40),(255,210,80))
    piv=[p for p in meta['parts'] if p['name']=='upper_arm_right'][0]['pivot']
    sl=layers['sleeve_upper_arm_right']
    def centroid(im):
        m=np.array(im)[...,3]>40; ys,xs=np.where(m); return xs.mean(),ys.mean()
    c0=centroid(sl); c1=centroid(_rot(sl,-45,(piv[0]*canvas[0],piv[1]*canvas[1])))
    assert abs(c1[0]-c0[0])+abs(c1[1]-c0[1])>30,(c0,c1)
    img=render_fitted(ENG,'moonlit-keep','hoodie',model='blue-duelist',pose={'upper_arm_right':-30})
    assert img.size==(1080,1920)
    print('wardrobe fitted PASS')
if __name__=='__main__': main()
