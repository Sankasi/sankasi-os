#!/usr/bin/env python3
# BL9802: measure the top bar tray in a grim PNG: usage pc5-tray-measure.py <png> <scale> <x0 px> <y0 logical> <y1 logical> <x1 logical>
# Measure the tray in a grim PNG of the bar's right island: ink items (columns with bright or saturated pixels over the
# island's dark fill), each item's ink height and the gaps between them, in logical px (divide by the scale).
import struct
import sys
import zlib


def png(path):
    d=open(path,'rb').read(); i=8; idat=b''; w=h=0
    while i<len(d):
        n,t=struct.unpack('>I4s',d[i:i+8]); c=d[i+8:i+8+n]; i+=12+n
        if t==b'IHDR': w,h,bd,ct=struct.unpack('>IIBB',c[:10])
        elif t==b'IDAT': idat+=c
    raw=zlib.decompress(idat); bpp=4 if ct==6 else 3; st=w*bpp; out=[]; prev=bytearray(st); p=0
    for y in range(h):
        f=raw[p]; line=bytearray(raw[p+1:p+1+st]); p+=1+st
        for x in range(st):
            a=line[x-bpp] if x>=bpp else 0; b=prev[x]; cc=prev[x-bpp] if x>=bpp else 0
            if f==1: line[x]=(line[x]+a)&255
            elif f==2: line[x]=(line[x]+b)&255
            elif f==3: line[x]=(line[x]+(a+b)//2)&255
            elif f==4:
                pa,pb,pc=abs(b-cc),abs(a-cc),abs(a+b-2*cc); pr=a if pa<=pb and pa<=pc else (b if pb<=pc else cc); line[x]=(line[x]+pr)&255
        out.append([tuple(line[x*bpp:x*bpp+3]) for x in range(w)]); prev=line
    return w,h,out
path=sys.argv[1]; scale=float(sys.argv[2]); x0=int(sys.argv[3]) if len(sys.argv)>3 else 0
w,h,px=png(path)
def ink(c): r,g,b=c; return max(c)>150 or (max(c)-min(c)>90 and max(c)>110)
y0=int(float(sys.argv[4])*scale) if len(sys.argv)>4 else 0; y1=int(float(sys.argv[5])*scale) if len(sys.argv)>5 else h
x1=int(float(sys.argv[6])*scale) if len(sys.argv)>6 else w
cols=[[y for y in range(y0,y1) if ink(px[y][x])] if x<x1 else [] for x in range(w)]
runs=[]; x=x0
while x<w:
    if cols[x]:
        s=x
        while x<w and cols[x]: x+=1
        runs.append([s,x-1])
    else: x+=1
# merge runs closer than 3 logical px (letters of the clock, the battery's bolt)
items=[]
for r in runs:
    if items and r[0]-items[-1][1]-1 < 3*scale: items[-1][1]=r[1]
    else: items.append(r)
prev=None
for s,e in items:
    ys=[y for x in range(s,e+1) for y in cols[x]]
    gap='' if prev is None else f'gap {(s-prev-1)/scale:5.1f}'
    print(f'x {s/scale:7.1f}-{e/scale:7.1f}  w {(e-s+1)/scale:5.1f}  ink h {(max(ys)-min(ys)+1)/scale:5.1f}  y {min(ys)/scale:4.1f}  {gap}')
    prev=e
