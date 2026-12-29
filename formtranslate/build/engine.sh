#!/usr/bin/env bash
# Builds ctranslate2's wheel for an x86_64 computer without Intel's Math Kernel Library and OpenMP.
#   formtranslate/build/engine.sh <triple> <python of the venv> <work folder>
# The wheel is <work folder>/wheel/ctranslate2-*.whl.
set -euo pipefail

[ $# -eq 3 ] || { echo "usage: formtranslate/build/engine.sh <triple> <python> <work>" >&2; exit 2; }
here() { (cd "$1" && { pwd -W 2>/dev/null || pwd; }); }
TRIPLE=$1
VPY=$(here "$(dirname "$2")")/$(basename "$2")
mkdir -p "$3/wheel"
WORK=$(here "$3")
JOBS=${JOBS:-$( (nproc || sysctl -n hw.ncpu) 2>/dev/null || echo 2)}

CTRANSLATE2=v4.9.2
CTRANSLATE2_COMMIT=270f605ba80d3c4dc5a73e6a40351420b3deab25
ONEDNN=v3.1.1
ONEDNN_COMMIT=64f6bcbcbab628e96f33a62c3e975f8535a7bde4
LLVM=19.1.7
LLVM_OPENMP_SHA256=bd7e6901ab086fd268750363017935fd4a717c153dad3c2aab86cb0140d9e3fe
LLVM_CMAKE_SHA256=11c5a28f90053b0c43d0dec3d0ad579347fc277199c005206b963c19aae514e3

export CMAKE_POLICY_VERSION_MINIMUM=3.5 CMAKE_BUILD_PARALLEL_LEVEL=$JOBS

source_of() {
  git -c core.autocrlf=false -c advice.detachedHead=false clone -q --depth 1 -b "$2" "$1" "$WORK/$4"
  [ "$(git -C "$WORK/$4" rev-parse HEAD)" = "$3" ] || { echo "$1 $2 is not the pinned commit" >&2; exit 1; }
}

llvm_part() {
  local file=$1-$LLVM.src.tar.xz
  curl -fsSL --retry 3 -o "$WORK/$file" "https://github.com/llvm/llvm-project/releases/download/llvmorg-$LLVM/$file"
  echo "$2  $WORK/$file" | shasum -a 256 -c - >/dev/null || { echo "$file does not match its pinned sha256" >&2; exit 1; }
  tar -xf "$WORK/$file" -C "$WORK/llvm"
  mv "$WORK/llvm/$1-$LLVM.src" "$WORK/llvm/$1"
}

echo "== fetching the pinned sources"
source_of https://github.com/oneapi-src/oneDNN.git "$ONEDNN" "$ONEDNN_COMMIT" onednn
source_of https://github.com/OpenNMT/CTranslate2.git "$CTRANSLATE2" "$CTRANSLATE2_COMMIT" ctranslate2
git -C "$WORK/ctranslate2" submodule --quiet update --init --depth 1 third_party/cpu_features third_party/spdlog

OPENMP=()
FLAGS=()
case "$TRIPLE" in
  x86_64-unknown-linux-gnu)
    FLAGS=(-DCMAKE_CXX_FLAGS=-msse4.1) ;;
  x86_64-pc-windows-msvc) ;;
  x86_64-apple-darwin)
    export MACOSX_DEPLOYMENT_TARGET=11.0
    echo "== building LLVM's OpenMP"
    mkdir "$WORK/llvm"
    llvm_part cmake "$LLVM_CMAKE_SHA256"
    llvm_part openmp "$LLVM_OPENMP_SHA256"
    cmake -S "$WORK/llvm/openmp" -B "$WORK/openmp-build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$WORK/openmp" \
      -DLIBOMP_ENABLE_SHARED=OFF -DLIBOMP_INSTALL_ALIASES=OFF -DLIBOMP_OMPD_SUPPORT=OFF -DOPENMP_ENABLE_LIBOMPTARGET=OFF >"$WORK/openmp.out"
    cmake --build "$WORK/openmp-build" --target install >>"$WORK/openmp.out" 2>&1 || { tail -40 "$WORK/openmp.out" >&2; exit 1; }
    OPENMP=("-DOpenMP_C_FLAGS=-Xpreprocessor -fopenmp -I$WORK/openmp/include" -DOpenMP_C_LIB_NAMES=omp
      "-DOpenMP_CXX_FLAGS=-Xpreprocessor -fopenmp -I$WORK/openmp/include" -DOpenMP_CXX_LIB_NAMES=omp
      "-DOpenMP_omp_LIBRARY=$WORK/openmp/lib/libomp.a") ;;
  *) echo "ctranslate2 is built here for x86_64 only, not for $TRIPLE" >&2; exit 2 ;;
esac

echo "== building oneDNN $ONEDNN"
cmake -S "$WORK/onednn" -B "$WORK/onednn-build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$WORK/dnnl" -DCMAKE_INSTALL_LIBDIR=lib \
  -DONEDNN_LIBRARY_TYPE=STATIC -DONEDNN_CPU_RUNTIME=OMP -DONEDNN_BUILD_EXAMPLES=OFF -DONEDNN_BUILD_TESTS=OFF -DONEDNN_BUILD_GRAPH=OFF \
  -DONEDNN_ENABLE_WORKLOAD=INFERENCE "-DONEDNN_ENABLE_PRIMITIVE=CONVOLUTION;REORDER" ${OPENMP[@]+"${OPENMP[@]}"} >"$WORK/onednn.out"
cmake --build "$WORK/onednn-build" --config Release --target install >>"$WORK/onednn.out" 2>&1 || { tail -40 "$WORK/onednn.out" >&2; exit 1; }

echo "== building ctranslate2 $CTRANSLATE2"
cmake -S "$WORK/ctranslate2" -B "$WORK/ctranslate2-build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$WORK/engine" -DCMAKE_INSTALL_LIBDIR=lib \
  -DCMAKE_PREFIX_PATH="$WORK/dnnl" -DBUILD_CLI=OFF -DWITH_MKL=OFF -DWITH_DNNL=ON -DOPENMP_RUNTIME=COMP \
  ${OPENMP[@]+"${OPENMP[@]}"} ${FLAGS[@]+"${FLAGS[@]}"} >"$WORK/ctranslate2.out"
cmake --build "$WORK/ctranslate2-build" --config Release --target install >>"$WORK/ctranslate2.out" 2>&1 || { tail -40 "$WORK/ctranslate2.out" >&2; exit 1; }

echo "== making the wheel"
PACKAGE=$WORK/ctranslate2/python
cp "$WORK/ctranslate2/README.md" "$PACKAGE/"
case "$TRIPLE" in *windows*) cp "$WORK/engine/bin/ctranslate2.dll" "$PACKAGE/ctranslate2/" ;; esac
CTRANSLATE2_ROOT=$WORK/engine "$VPY" -m pip wheel --quiet --disable-pip-version-check --no-deps --wheel-dir "$WORK/wheel" "$PACKAGE"
ls "$WORK/wheel"
