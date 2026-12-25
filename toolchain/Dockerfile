FROM debian:bookworm-slim AS builder

ARG TARGET=arm-wince-mingw32ce
ARG PREFIX=/opt/wince
ARG BINUTILS_REF=ce-2.33.1
ARG GCC_REF=ce-9.2.0
ARG MINGWRT_REF=master
ARG W32API_REF=wip

ENV PATH="${PREFIX}/bin:${PATH}"

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates git build-essential bison flex texinfo autotools-dev \
    libgmp-dev libmpfr-dev libmpc-dev zlib1g-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build

RUN git clone --depth 1 --branch "${BINUTILS_REF}" \
    https://github.com/MaxKellermann/binutils-gdb.git binutils

RUN mkdir binutils-build && cd binutils-build \
    && ../binutils/configure \
        --target="${TARGET}" --prefix="${PREFIX}" \
        --disable-nls --disable-werror --disable-unit-tests \
        --disable-gdb --disable-sim --disable-gdbserver \
        --disable-libdecnumber --disable-readline \
    && make -j"$(nproc)" && make install

RUN git clone --depth 1 --branch "${GCC_REF}" \
    https://github.com/MaxKellermann/gcc.git gcc

RUN mkdir gcc-build && cd gcc-build \
    && ../gcc/configure \
        --target="${TARGET}" --prefix="${PREFIX}" \
        --with-gnu-as --with-gnu-ld --enable-languages=c \
        --disable-multilib --disable-shared --disable-threads \
        --disable-nls --disable-win32-registry --disable-libssp \
        --disable-libgomp --without-newlib --disable-__cxa_atexit \
    && make -j"$(nproc)" all-gcc && make install-gcc

RUN cd gcc-build \
    && make configure-target-libgcc \
    && make -C "${TARGET}/libgcc" -j"$(nproc)" libgcc.a \
    && GCC_VERSION="$(${TARGET}-gcc -dumpfullversion)" \
    && GCC_LIBDIR="${PREFIX}/lib/gcc/${TARGET}/${GCC_VERSION}" \
    && mkdir -p "${GCC_LIBDIR}" \
    && cp "${TARGET}/libgcc/libgcc.a" "${GCC_LIBDIR}/libgcc.a" \
    && ${TARGET}-ranlib "${GCC_LIBDIR}/libgcc.a" \
    && test "$(${TARGET}-gcc -print-libgcc-file-name)" = "${GCC_LIBDIR}/libgcc.a" \
    && test -s "${GCC_LIBDIR}/libgcc.a" \
    && ls -lh "${GCC_LIBDIR}/libgcc.a"

RUN git clone --depth 1 --branch "${MINGWRT_REF}" \
    https://github.com/MaxKellermann/mingwrt.git mingwrt \
    && git clone --depth 1 --branch "${W32API_REF}" \
    https://github.com/MaxKellermann/w32api.git w32api

RUN for module in mingwrt w32api; do \
        cp /usr/share/misc/config.guess "$module/" && \
        cp /usr/share/misc/config.sub "$module/" || exit 1; \
    done

RUN mkdir mingwrt-build && cd mingwrt-build \
    && ../mingwrt/configure \
        --host="${TARGET}" --target="${TARGET}" --prefix="${PREFIX}" \
    && make -j"$(nproc)" && make install \
    && test -f "${PREFIX}/${TARGET}/include/string.h"

RUN mkdir w32api-build && cd w32api-build \
    && ../w32api/configure \
        --host="${TARGET}" --target="${TARGET}" --prefix="${PREFIX}" \
    && make -j"$(nproc)" && make install \
    && test -f "${PREFIX}/${TARGET}/include/windows.h" \
    && test -s "${PREFIX}/${TARGET}/lib/libcoredll.a"


FROM debian:bookworm-slim

ARG RUST_VERSION=1.100.1
ARG RUST_TARGET=armv5te-unknown-linux-gnueabi

RUN apt-get update && apt-get install -y --no-install-recommends \
    clang-16 lld-16 llvm-16 ca-certificates curl libzstd1 zlib1g \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /opt/wince/bin/ /opt/wince/bin/
COPY --from=builder /opt/wince/arm-wince-mingw32ce/ /opt/wince/arm-wince-mingw32ce/

RUN rm -f /opt/wince/bin/*gcc* \
    /opt/wince/bin/*cpp* \
    /opt/wince/bin/*gcov*

ENV RUSTUP_HOME=/opt/rustup
ENV CARGO_HOME=/opt/cargo
ENV PATH="/opt/cargo/bin:/opt/wince/bin:${PATH}"
ENV WINCE_RUST_SYSROOT=/opt/wince/rust-sysroot

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --profile minimal --default-toolchain "${RUST_VERSION}"

RUN rustup target add "${RUST_TARGET}" \
    && rustup component add rust-src rustfmt

COPY toolchain/sysroot/ /tmp/sysroot/

RUN HOST="$(rustc -vV | sed -n 's/^host: //p')" \
    && HOST_ENV="$(echo "${HOST}" | tr '[:lower:]-' '[:upper:]_')" \
    && TARGET_ENV="$(echo "${RUST_TARGET}" | tr '[:lower:]-' '[:upper:]_')" \
    && env \
        "CARGO_TARGET_${HOST_ENV}_LINKER=clang-16" \
        "CARGO_TARGET_${TARGET_ENV}_RUSTFLAGS=-C embed-bitcode=yes -C panic=abort -C llvm-args=--arm-assume-misaligned-load-store -C target-feature=+strict-align" \
        RUSTC_BOOTSTRAP=1 \
        cargo build \
            --manifest-path /tmp/sysroot/Cargo.toml \
            -Z build-std=core,alloc,compiler_builtins \
            --target "${RUST_TARGET}" \
            --target-dir /tmp/sysroot-build \
            --release \
    && DEST="${WINCE_RUST_SYSROOT}/lib/rustlib/${RUST_TARGET}/lib" \
    && mkdir -p "${DEST}" \
    && find /tmp/sysroot-build -type f \
        \( -name 'libcore-*.rlib' \
        -o -name 'liballoc-*.rlib' \
        -o -name 'libcompiler_builtins-*.rlib' \) \
        -exec cp {} "${DEST}/" \; \
    && ls -lh "${DEST}" \
    && rm -rf /tmp/sysroot /tmp/sysroot-build

RUN rustc --version && cargo --version && clang-16 --version \
    && arm-wince-mingw32ce-as --version \
    && arm-wince-mingw32ce-ld --version \
    && test -s /opt/wince/arm-wince-mingw32ce/lib/libcoredll.a \
    && DEST="${WINCE_RUST_SYSROOT}/lib/rustlib/${RUST_TARGET}/lib" \
    && test -s "${DEST}"/libcore-*.rlib \
    && test -s "${DEST}"/liballoc-*.rlib \
    && test -s "${DEST}"/libcompiler_builtins-*.rlib

COPY crates/cargo-wince/ /tmp/cargo-wince/

RUN RUSTFLAGS="-C linker=clang-16" \
    cargo install \
        --path /tmp/cargo-wince \
        --root "${CARGO_HOME}" \
    && test -x "${CARGO_HOME}/bin/cargo-wince" \
    && rm -rf /tmp/cargo-wince

RUN cargo wince build-builtins \
    && test -s /opt/wince/arm-wince-mingw32ce/lib/libcompiler_builtins.a

WORKDIR /workspace

CMD ["/bin/bash"]
