"""Install the locally verified offline payload on the exact mounted PPW5.
No launch, book operation, SSH connection or unrelated device mutation.
"""
from pathlib import Path
import hashlib,json,os,plistlib,shutil,subprocess,zipfile

repo=Path('/Users/thienel/hhnthienn/dev/linhtinh/verso-project/Verso')
volume=Path('/Volumes/Kindle')
record=json.loads(Path('/private/tmp/ppw5-install-backup.json').read_text())
backup=Path(record['backup'])
payload=repo/'target/package/ppw5-fresh-payload'
receipt_path=repo/'docs/ppw5-fresh-install/evidence/installation.json'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
info=plistlib.loads(subprocess.check_output(['diskutil','info','-plist',str(volume)]))
assert info['VolumeUUID']=='97AC1FA0-7556-3F30-B461-C7DC14A034A6' and info['Writable']
assert info['FilesystemType']=='msdos'
assert sha(volume/'verso-redesign/verso-redesign')==record['old_app_sha256']
assert sha(volume/'verso-redesign/verso-redesign.sh')==record['old_launcher_sha256']
# Original/Redesign book trees and original apps must still match the backup receipt.
preserved=json.loads((backup/'preserved-files.json').read_text())
for rel,h in preserved.items():assert sha(volume/rel)==h,rel
assert (backup/'verso-redesign/installed.json').is_file()
assert (backup/'documents/Verso Redesign.sh.sdr/icon.png').is_file()
manifest=json.loads((payload/'verso-redesign/installed.json').read_text())
files={}
for component in manifest['components']:
    for name in component['files']:
        rel=Path(component['install'])/name
        assert not rel.is_absolute() and '..' not in rel.parts
        assert str(rel).startswith(('verso-redesign/','extensions/verso-redesign/')) or str(rel)=='documents/Verso Redesign.sh'
        path=payload/rel
        assert path.is_file() and not path.is_symlink()
        files[str(rel)]=sha(path)
assert len(files)==98
assert not (payload/'verso-redesign/data/settings.json').exists()
assert not (payload/'verso-redesign/cache').exists()
assert not (payload/'verso-redesign/data/books').exists()
# Pre-copy the complete clean app while the old installation is still intact.
new=volume/'.verso-redesign-fresh-new'
old=volume/'.verso-redesign-fresh-old'
assert not new.exists() and not old.exists()
shutil.copytree(payload/'verso-redesign',new)
# Manifest is the final publication, after entrypoints and every payload file.
(new/'installed.json').unlink()
for rel,h in files.items():
    if rel.startswith('verso-redesign/'):
        assert sha(new/Path(rel).relative_to('verso-redesign'))==h,rel
for p in [new,*new.rglob('*')]:
    if p.is_dir():p.chmod(0o755)
    else:
        data=p.read_bytes();p.chmod(0o755 if data.startswith((b'#!',b'\x7fELF')) else 0o644)
os.sync()
os.replace(volume/'verso-redesign',old)
os.replace(new,volume/'verso-redesign')
for rel,h in files.items():
    if rel.startswith('verso-redesign/'):continue
    target=volume/rel;target.parent.mkdir(parents=True,exist_ok=True)
    temp=target.with_name('.'+target.name+'.fresh-tmp')
    assert not temp.exists()
    shutil.copyfile(payload/rel,temp)
    data=temp.read_bytes();temp.chmod(0o755 if data.startswith((b'#!',b'\x7fELF')) else 0o644)
    assert sha(temp)==h
    os.replace(temp,target)
# Replace only Redesign's derived launcher cover cache.
sdr=volume/'documents/Verso Redesign.sh.sdr'
if sdr.exists():shutil.rmtree(sdr)
sdr.mkdir();shutil.copyfile(repo/'docs/ppw5-fresh-install/redesign-cover.png',sdr/'icon.png')
sdr.chmod(0o755);(sdr/'icon.png').chmod(0o644)
# Local offline installed manifest is published last.
manifest_target=volume/'verso-redesign/installed.json'
temp=manifest_target.with_name('.installed.json.fresh-tmp')
shutil.copyfile(payload/'verso-redesign/installed.json',temp);temp.chmod(0o644)
with temp.open('rb')as f:os.fsync(f.fileno())
os.replace(temp,manifest_target)
os.sync()
for rel,h in files.items():assert sha(volume/rel)==h,rel
assert sha(manifest_target)==sha(payload/'verso-redesign/installed.json')
assert sha(sdr/'icon.png')==sha(repo/'docs/ppw5-fresh-install/redesign-cover.png')
for rel,h in preserved.items():assert sha(volume/rel)==h,rel
for rel in ['data/settings.json','data/books','data/stats','data/annotations','cache','update','sleep','verso-redesign.log']:
    assert not (volume/'verso-redesign'/rel).exists(),rel
executables=[]
for rel in files:
    path=volume/rel
    if path.read_bytes().startswith((b'#!',b'\x7fELF')):
        assert os.access(path,os.R_OK|os.X_OK),rel
        executables.append(rel)
assert os.access(volume/'verso-redesign/data',os.R_OK|os.W_OK|os.X_OK)
# All replacement bytes and owner preservation passed; redundant device copy goes.
shutil.rmtree(old)
os.sync()
receipt={'volume_uuid':info['VolumeUUID'],'filesystem':info['FilesystemType'],'backup':str(backup),
         'installed_files':files,'installed_manifest_sha256':sha(manifest_target),
         'fresh_redesign_data':True,'first_launch_onboarding':True,'launched':False,
         'owner_preserved_file_count':len(preserved),'owner_preserved_hashes_verified':True,
         'cover_cache_sha256':sha(sdr/'icon.png'),'read_execute_access_verified':executables,
         'data_directory_writable':True,'canonical_package_modes':{'executable':'0755','regular':'0644','directory':'0755'},
         'fat_mount_modes_note':'FAT presents synthetic mount permissions; host chmod/access verified. Device launch is still unexecuted.'}
receipt_path.write_text(json.dumps(receipt,indent=2)+'\n')
print(json.dumps({k:v for k,v in receipt.items()if k not in ['installed_files','read_execute_access_verified']},indent=2))
