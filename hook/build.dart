import 'dart:io';

import 'package:code_assets/code_assets.dart';
import 'package:flutter_rust_bridge_hooks/flutter_rust_bridge_hooks.dart';

void main(List<String> args) async {
  await build(args, (input, output) async {
    final environment = <String, String>{};
    if (input.config.code.targetOS == OS.android) {
      final code = input.config.code;
      final compiler = code.cCompiler!.compiler;
      final result = await Process.run(compiler.toFilePath(), [
        '-print-resource-dir',
      ]);
      if (result.exitCode != 0) {
        throw StateError('Unable to locate NDK Clang resource directory');
      }
      final resource = (result.stdout as String).trim();
      final triple = switch (code.targetArchitecture) {
        Architecture.arm64 => 'aarch64-linux-android',
        Architecture.x64 => 'x86_64-linux-android',
        Architecture.arm => 'armv7-linux-androideabi',
        _ => throw UnsupportedError('Unsupported Android Rust architecture'),
      };
      final includeTriple = triple == 'armv7-linux-androideabi'
          ? 'arm-linux-androideabi'
          : triple;
      final sysroot = compiler.resolve('../sysroot').toFilePath();
      // The FRB hook supplies the sysroot, but bindgen also needs Clang's builtin
      // headers (stdbool.h etc.) from the same NDK, independently of host LLVM.
      environment['BINDGEN_EXTRA_CLANG_ARGS_${triple.replaceAll('-', '_')}'] =
          '--sysroot="$sysroot" -I"$sysroot/usr/include/$includeTriple" -resource-dir="$resource"';
    }
    await FlutterRustBridgeNativeAssetsBuilder(
      cratePath: 'rust',
      extraCargoEnvironmentVariables: environment,
    ).run(input: input, output: output);
  });
}
