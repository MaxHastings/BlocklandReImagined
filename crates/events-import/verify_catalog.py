"""Independent source hashes + registration identities + native UI table comparison."""
import hashlib,json,re,sys,zipfile
from pathlib import Path
from boundary import require, read_file, read_member, destination, replace_text, SCRIPT_LIMIT, ARCHIVE_ENTRIES, TOTAL_SCRIPT_LIMIT


def main():
    pack,reference,core,ui,out=map(Path,sys.argv[1:])
    pack=pack.resolve(strict=True);reference=reference.resolve(strict=True)
    core=core.resolve(strict=True);ui=ui.resolve(strict=True)
    catalog_path=pack/'catalog.json'
    catalog_bytes=read_file(catalog_path,4<<20)
    c=json.loads(catalog_bytes)
    require(c['schema_version']==1,'invalid catalog schema')
    # Report files may live in the generated pack, but may not replace any
    # source/proof/catalog file or original input, including linked aliases.
    out=destination(out,[reference,core,ui,catalog_path])
    identities={'inputs':set(),'outputs':set()}
    locations={}
    total_bytes=0
    source_paths=set()
    for s in c['sources']:
        source_name=s['path']
        require(source_name not in source_paths,f'duplicate source record: {source_name}')
        source_paths.add(source_name)
        path=(pack/s['copy_file']).resolve(strict=True)
        require(path.is_relative_to(pack) and path!=out,f'invalid proof path: {path}')
        b=read_file(path,SCRIPT_LIMIT)
        total_bytes+=len(b)
        require(total_bytes<=TOTAL_SCRIPT_LIMIT,'aggregate proof byte budget exceeded')
        require(len(b)==s['bytes'] and hashlib.sha256(b).hexdigest()==s['sha256'],f'proof size/hash mismatch: {source_name}')
        if s['kind']=='recovered_core':
            require(source_name=='recovered/core/allGameScripts-Vanilla.cs',f'invalid recovered source: {source_name}')
            original=read_file(core,SCRIPT_LIMIT)
        else:
            require(s['kind']=='primary_addon',f'invalid source kind: {s["kind"]}')
            prefix,package,member=source_name.split('/',2)
            require(prefix=='Add-Ons' and package not in ('','.','..') and not any(x in package for x in '/\\:'),f'invalid source package: {package}')
            archive=(reference/'Add-Ons'/(package+'.zip')).resolve(strict=True)
            require(archive.is_relative_to(reference),f'archive outside reference: {archive}')
            with zipfile.ZipFile(archive) as z:
                entries=z.infolist()
                require(len(entries)<=ARCHIVE_ENTRIES,f'too many archive members: {archive}')
                matches=[info for info in entries if info.filename==member]
                require(len(matches)==1,f'missing or ambiguous proof member: {member}')
                original=read_member(z,matches[0])
        require(original==b,f'proof differs from original: {source_name}')
        text=b.decode('utf-8-sig')
        for m in re.finditer(r'register(Input|Output)Event\s*\(\s*"([^"]+)"\s*,\s*"([^"]+)"',text):
            kind='inputs' if m[1]=='Input' else 'outputs'
            identity=(m[2].lower(),m[3].lower())
            identities[kind].add(identity)
            line=text.count('\n',0,m.start())+1
            locations.setdefault((source_name,line,kind),set()).add(identity)
    for k in identities:
        require(len(c[k])==len({(d['class_name'].lower(),d['name'].lower()) for d in c[k]}),f'duplicate {k} identities')
        require(identities[k]=={(d['class_name'].lower(),d['name'].lower()) for d in c[k]},f'{k} identities differ from original')
        for d in c[k]:
            identity=(d['class_name'].lower(),d['name'].lower())
            require(identity in locations.get((d['source'],d['source_line'],k),set()),f'incorrect registration location: {d["name"]}')
    u=json.loads(read_file(ui,16<<20))['data']['event_tables'];outs={(d['class_name'].lower(),d['name'].lower()):d for d in c['outputs']}
    ui_identities={(d['class'].lower(),d['name'].lower()) for d in u['outputs']}
    require(len(ui_identities)==len(u['outputs']) and ui_identities==set(outs),'UI output identities differ from catalog')
    for d in u['outputs']:
        n=outs[(d['class'].lower(),d['name'].lower())];params=[]
        for p in d['params']:
            p=p.copy()
            if p['type']=='datablock':p['class_name']=p.pop('class')
            if p['type']=='vector':p['max_length']=p.pop('max')
            params.append(p)
        require(params==n['params'] and d['append_client']==n['append_client'],f'UI parameter mismatch: {d["name"]}')
    require(len(c['inputs'])==16 and len(c['outputs'])==65 and len(u['outputs'])==65,'unexpected stock event registration counts')
    report={'passed':True,'inputs':16,'outputs':65,'source_records':len(c['sources']),'source_bytes_identical':True,'source_line_numbers_verified':True,'ui_outputs_equal':65,'ui_core_inputs':len(u['inputs']),'additional_inputs':sorted(identities['inputs']-{(d['class'].lower(),d['name'].lower()) for d in u['inputs']}),'scanned_packages':len(c['scope']['scanned_packages']),'sha256':hashlib.sha256(catalog_bytes).hexdigest()}
    text=json.dumps(report,indent=2)+'\n'
    replace_text(out,text)
    print(text,end='')


if __name__=='__main__':main()
