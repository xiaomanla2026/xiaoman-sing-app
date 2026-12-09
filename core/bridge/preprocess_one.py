# -*- coding: utf-8 -*-
"""官方 DDSP-SVC 6.3 preprocess.py 的单进程版。

为什么不用官方那个：它在 Windows 上用 ProcessPoolExecutor(spawn) 跑，
而配置对象 DotDict 的 __getattr__ 对未知属性返回 None 而不是抛 AttributeError，
pickle 子进程时会把 __reduce__ 当成 None 去调用 → "'NoneType' object is not callable"。
Linux 上 fork 不序列化这些，所以官方只在 Windows 踩。

这里直接调官方自己的 _worker_init / _process_file（同一套抽取器、同一个产物格式），
只是不建进程池、一个文件一个文件跑。参数和官方一致：-c config [-d cpu|cuda] [--store_dtype fp16|fp32]
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import numpy as np
import torch

from logger import utils
import preprocess as P


def main():
    cmd = P.parse_args(sys.argv[1:])
    device = cmd.device
    if device is None:
        device = 'cuda' if torch.cuda.is_available() else 'cpu'
    args = utils.load_config(cmd.config)
    sample_rate = args.data.sampling_rate
    hop_size = args.data.block_size
    extensions = args.data.extensions
    store_dtype = np.float16 if cmd.store_dtype == 'fp16' else np.float32
    print(f'device={device} store_dtype={cmd.store_dtype}')

    P._worker_init(args, device, store_dtype)

    jobs = ((args.data.train_path, args.model.use_pitch_aug), (args.data.valid_path, False))
    for path, use_pitch_aug in jobs:
        if not os.path.isdir(os.path.join(path, 'audio')):
            print(f'[skip] {path}/audio 不存在')
            continue
        src = os.path.join(path, 'audio')
        files = utils.traverse_dir(src, extensions=extensions, is_pure=True, is_sort=True, is_ext=True)
        print(f'{path}: {len(files)} 个文件')
        pitch_aug_dict = {}
        done = 0
        for file in files:
            try:
                keyshift = P._process_file(file, path, sample_rate, hop_size, use_pitch_aug, extensions)
            except Exception as err:  # 单个文件坏了不拖垮整批（官方也是这么处理的）
                print(f'[error] {file}: {err}')
                continue
            if keyshift is not None:
                pitch_aug_dict[file] = keyshift
            done += 1
            if done % 20 == 0:
                print(f'  {done}/{len(files)}')
        if pitch_aug_dict:
            np.save(os.path.join(path, 'pitch_aug_dict.npy'), pitch_aug_dict)
        print(f'{path} 完成：{done}/{len(files)}')
    print('全部预处理完成')


if __name__ == '__main__':
    main()
