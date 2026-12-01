import re,json,sys
def rsc(path):
    import gzip
    b=open(path,'rb').read()
    if b[:2]==b'\x1f\x8b': b=gzip.decompress(b)
    t=b.decode('utf-8','ignore')
    chunks=re.findall(r'self\.__next_f\.push\(\[1,"(.*?)"\]\)',t,flags=re.S)
    out=[]
    for c in chunks:
        try: out.append(json.loads('"'+c+'"'))
        except Exception: pass
    return ''.join(out)
def models(s):
    dec=json.JSONDecoder(); res={}
    for m in re.finditer(r'"(?:initialModels|models)":\[\{',s):
        try: arr,_=dec.raw_decode(s[m.end()-2:])
        except Exception: continue
        for o in arr:
            if isinstance(o,dict) and 'intelligenceIndex' in o and 'name' in o:
                k=o.get('slug') or (o.get('release') or {}).get('slug','')+'|'+str(o.get('name'))
                res.setdefault(k,o)
    if res: return res
    return models_old(s)
def models_old(s):
    """Find every JSON object having intelligenceIndex and a name, via arrays of model objects."""
    res={}
    dec=json.JSONDecoder()
    for m in re.finditer(r'\{"id":"[0-9a-f-]{36}",',s):
        try: o,_=dec.raw_decode(s[m.start():])
        except Exception: continue
        if 'intelligenceIndex' in o and 'name' in o:
            k=o.get('slug') or (o.get('release') or {}).get('slug','')+'|'+str(o.get('name'))
            if k not in res: res[k]=o
    return res
def versions(s):
    return sorted(set(re.findall(r'Intelligence Index v?(\d+\.\d+(?:\.\d+)?)',s)))
if __name__=='__main__':
    s=rsc(sys.argv[1]); ms=models(s)
    print(sys.argv[1], 'versions', versions(s), 'models', len(ms))
