import sys, zipfile, json, hashlib
from decimal import Decimal
from pathlib import Path

FLAMETHROWER = 'resourcepacks/iris_moves/data/cobblemon/action_effects/moves/flamethrower.json'
OLD_PAUSES = (Decimal('0.349'), Decimal('0.349'), Decimal('0.299'), Decimal('3.049'))
NEW_PAUSES = (Decimal('0.349'), Decimal('1.249'), Decimal('0.249'), Decimal('2.199'))
EXPECTED_RELEASE = Decimal('1.847')
EXPECTED_TOTAL = Decimal('4.046')
EXPECTED_OLD_HOLDS = ['effects']
EXPECTED_NEW_HOLDS = ['effects', 'recoil']

def _reject_constant(token):
    raise ValueError(f'Invalid JSON constant: {token}')

def _no_duplicate_keys(pairs):
    obj = {}
    for key, value in pairs:
        if key in obj:
            raise ValueError(f'Duplicate JSON key: {key!r}')
        obj[key] = value
    return obj

def _load_json_exact(raw, label):
    try:
        return json.loads(
            raw.decode('utf-8'),
            parse_float=Decimal,
            parse_constant=_reject_constant,
            object_pairs_hook=_no_duplicate_keys,
        )
    except (UnicodeDecodeError, json.JSONDecodeError, ValueError) as exc:
        raise AssertionError(f'Invalid JSON in {label}: {exc}') from exc

def _assert_exact_json(before_val, after_val, path):
    assert type(before_val) is type(after_val), f'Type mismatch at {path}: {type(before_val)} vs {type(after_val)}'
    if isinstance(before_val, dict):
        assert list(before_val.keys()) == list(after_val.keys()), f'Key mismatch at {path}: {list(before_val.keys())} vs {list(after_val.keys())}'
        for k in before_val:
            _assert_exact_json(before_val[k], after_val[k], f'{path}.{k}')
    elif isinstance(before_val, list):
        assert len(before_val) == len(after_val), f'Length mismatch at {path}: {len(before_val)} vs {len(after_val)}'
        for i, (b_item, a_item) in enumerate(zip(before_val, after_val)):
            _assert_exact_json(b_item, a_item, f'{path}[{i}]')
    else:
        assert before_val == after_val, f'Value mismatch at {path}: {before_val!r} vs {after_val!r}'

def _assert_dict_except(before_obj, after_obj, excluded_key, path):
    assert type(before_obj) is dict and type(after_obj) is dict, f'Expected dicts at {path}'
    assert list(before_obj.keys()) == list(after_obj.keys()), f'Key mismatch at {path}'
    for k in before_obj:
        if k != excluded_key:
            _assert_exact_json(before_obj[k], after_obj[k], f'{path}.{k}')

def _find_single_keyframe(keyframes, kf_type, path):
    assert isinstance(keyframes, list) and all(type(kf) is dict for kf in keyframes), f'Invalid keyframes at {path}'
    matches = [i for i, kf in enumerate(keyframes) if kf.get('type') == kf_type]
    assert len(matches) == 1, f'Expected 1 {kf_type!r} keyframe at {path}, got {len(matches)}'
    return matches[0]

def _verify_flamethrower(before_raw, after_raw):
    assert before_raw != after_raw, 'flamethrower.json bytes unchanged'
    old_data = _load_json_exact(before_raw, 'before:' + FLAMETHROWER)
    new_data = _load_json_exact(after_raw, 'after:' + FLAMETHROWER)
    _assert_dict_except(old_data, new_data, 'timeline', '$')

    old_tl = old_data.get('timeline')
    new_tl = new_data.get('timeline')
    assert isinstance(old_tl, list) and isinstance(new_tl, list), 'Expected timeline lists'
    assert len(old_tl) >= 5 and len(new_tl) == len(old_tl), f'Unexpected timeline length: {len(old_tl)} vs {len(new_tl)}'
    _assert_exact_json(old_tl[5:], new_tl[5:], '$.timeline[5:]')

    old_t0, new_t0 = old_tl[0], new_tl[0]
    _assert_dict_except(old_t0, new_t0, 'holds', '$.timeline[0]')
    assert old_t0.get('type') == 'add_holds' and new_t0.get('type') == 'add_holds', 'Expected add_holds at timeline[0]'
    assert 'holds' in old_t0 and 'holds' in new_t0, 'Missing holds at timeline[0]'
    _assert_exact_json(old_t0['holds'], EXPECTED_OLD_HOLDS, 'before:$.timeline[0].holds')
    _assert_exact_json(new_t0['holds'], EXPECTED_NEW_HOLDS, 'after:$.timeline[0].holds')

    old_pauses = []
    new_pauses = []
    for idx, (exp_old, exp_new) in enumerate(zip(OLD_PAUSES, NEW_PAUSES), start=1):
        old_step, new_step = old_tl[idx], new_tl[idx]
        _assert_dict_except(old_step, new_step, 'keyframes', f'$.timeline[{idx}]')
        assert old_step.get('type') == 'parallel' and new_step.get('type') == 'parallel', f'Expected parallel at timeline[{idx}]'
        old_kfs, new_kfs = old_step.get('keyframes'), new_step.get('keyframes')
        old_p_idx = _find_single_keyframe(old_kfs, 'pause', f'before:$.timeline[{idx}].keyframes')
        new_p_idx = _find_single_keyframe(new_kfs, 'pause', f'after:$.timeline[{idx}].keyframes')
        assert old_p_idx == new_p_idx, f'Pause keyframe index changed at timeline[{idx}]'
        assert len(old_kfs) == len(new_kfs), f'Keyframe count changed at timeline[{idx}]'

        remove_idx = None
        if idx == 4:
            old_r_idx = _find_single_keyframe(old_kfs, 'remove_holds', 'before:$.timeline[4].keyframes')
            new_r_idx = _find_single_keyframe(new_kfs, 'remove_holds', 'after:$.timeline[4].keyframes')
            assert old_r_idx == new_r_idx and old_r_idx != old_p_idx, 'remove_holds keyframe index mismatch at timeline[4]'
            remove_idx = old_r_idx

        for kf_idx, (old_kf, new_kf) in enumerate(zip(old_kfs, new_kfs)):
            kf_path = f'$.timeline[{idx}].keyframes[{kf_idx}]'
            if kf_idx == old_p_idx:
                _assert_dict_except(old_kf, new_kf, 'pause', kf_path)
                assert 'pause' in old_kf and 'pause' in new_kf, f'Missing pause at {kf_path}'
                assert type(old_kf['pause']) is Decimal and old_kf['pause'] == exp_old, f'Unexpected old pause at {kf_path}: {old_kf["pause"]!r}'
                assert type(new_kf['pause']) is Decimal and new_kf['pause'] == exp_new, f'Unexpected new pause at {kf_path}: {new_kf["pause"]!r}'
                old_pauses.append(old_kf['pause'])
                new_pauses.append(new_kf['pause'])
            elif kf_idx == remove_idx:
                _assert_dict_except(old_kf, new_kf, 'holds', kf_path)
                assert 'holds' in old_kf and 'holds' in new_kf, f'Missing holds at {kf_path}'
                _assert_exact_json(old_kf['holds'], EXPECTED_OLD_HOLDS, f'before:{kf_path}.holds')
                _assert_exact_json(new_kf['holds'], EXPECTED_NEW_HOLDS, f'after:{kf_path}.holds')
            else:
                _assert_exact_json(old_kf, new_kf, kf_path)

    assert sum(old_pauses) == EXPECTED_TOTAL, f'Unexpected old pause total: {sum(old_pauses)}'
    assert sum(new_pauses) == EXPECTED_TOTAL, f'Unexpected new pause total: {sum(new_pauses)}'
    assert sum(new_pauses) == sum(old_pauses), 'Pause total changed'
    assert sum(new_pauses[:3]) == EXPECTED_RELEASE, f'Unexpected release time: {sum(new_pauses[:3])}'

base, mega, jar = map(Path, sys.argv[1:])
with zipfile.ZipFile(base) as before, zipfile.ZipFile(mega) as pack, zipfile.ZipFile(jar) as final:
    assert final.testzip() is None
    assert len(final.namelist()) == len(set(final.namelist()))
    names = lambda z: {n for n in z.namelist() if not n.endswith('/')}
    assets = names(pack) - {'pack.mcmeta'}
    assert len(assets)==15
    assert FLAMETHROWER in names(before)
    assert FLAMETHROWER not in assets
    assert before.namelist().count(FLAMETHROWER) == 1
    assert final.namelist().count(FLAMETHROWER) == 1
    changed_classes={'irisflare/'+n+'.class' for n in ('Iris$Shot','Iris$Brush','Pulse')}
    changed=changed_classes | {FLAMETHROWER}
    added={'irisflare/'+n+'.class' for n in ('Inferno','LivePose','Nozzle','Emitter')}
    assert names(final) == names(before) | assets | added
    for n in assets:
        assert pack.read(n) == final.read(n)
        if n.endswith('.json'):
            json.loads(final.read(n))
    assert {n for n in names(before) if final.read(n) != before.read(n)} == changed
    _verify_flamethrower(before.read(FLAMETHROWER), final.read(FLAMETHROWER))
    for f in changed_classes | added:
        assert final.read(f) == (Path('out') / f).read_bytes()
    print(len(names(before)), 'prior files, 4 changed (3 classes + flamethrower.json), +15 assets, +4 classes')
    print(hashlib.sha256(jar.read_bytes()).hexdigest())
