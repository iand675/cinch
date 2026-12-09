//! Embedded LLVM ORC JIT (optional `jit` feature).
//!
//! The backend consumes LLVM IR text produced by [`crate::codegen`]. LLVM's
//! C API provides LLJIT, so this module does not need a C++ shim or an
//! `llvm-sys` dependency. The LLVM shared library is linked only when the
//! feature is enabled; a build without it keeps the ordinary clang path.

use crate::interface::JsonValue;
use crate::{Error, Result};
use std::collections::BTreeMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Once;

type LLVMErrorRef = *mut c_void;
type LLVMContextRef = *mut c_void;
type LLVMModuleRef = *mut c_void;
type LLVMMemoryBufferRef = *mut c_void;
type LLVMOrcLLJITRef = *mut c_void;
type LLVMOrcLLJITBuilderRef = *mut c_void;
type LLVMOrcJITTargetMachineBuilderRef = *mut c_void;
type LLVMTargetMachineRef = *mut c_void;
type LLVMPassBuilderOptionsRef = *mut c_void;
type LLVMOrcThreadSafeContextRef = *mut c_void;
type LLVMOrcThreadSafeModuleRef = *mut c_void;
type LLVMOrcExecutionSessionRef = *mut c_void;
type LLVMOrcJITDylibRef = *mut c_void;
type LLVMOrcDefinitionGeneratorRef = *mut c_void;
type LLVMOrcResourceTrackerRef = *mut c_void;

#[allow(dead_code)]
extern "C" {
    fn LLVMInitializeAArch64TargetInfo();
    fn LLVMInitializeAArch64Target();
    fn LLVMInitializeAArch64TargetMC();
    fn LLVMInitializeAArch64AsmPrinter();
    fn LLVMInitializeAArch64AsmParser();
    fn LLVMInitializeX86TargetInfo();
    fn LLVMInitializeX86Target();
    fn LLVMInitializeX86TargetMC();
    fn LLVMInitializeX86AsmPrinter();
    fn LLVMInitializeX86AsmParser();

    fn LLVMContextCreate() -> LLVMContextRef;
    fn LLVMCreateMemoryBufferWithMemoryRangeCopy(
        data: *const c_char,
        len: usize,
        name: *const c_char,
    ) -> LLVMMemoryBufferRef;
    fn LLVMCreateMemoryBufferWithContentsOfFile(
        path: *const c_char,
        out: *mut LLVMMemoryBufferRef,
        message: *mut *mut c_char,
    ) -> c_int;
    fn LLVMParseIRInContext(
        context: LLVMContextRef,
        buffer: LLVMMemoryBufferRef,
        module: *mut LLVMModuleRef,
        message: *mut *mut c_char,
    ) -> c_int;
    fn LLVMDisposeMessage(message: *mut c_char);
    fn LLVMDisposeModule(module: LLVMModuleRef);
    fn LLVMGetNamedFunction(module: LLVMModuleRef, name: *const c_char) -> *mut c_void;
    fn LLVMSetValueName2(value: *mut c_void, name: *const c_char, len: usize);
    fn LLVMGetDataLayoutStr(module: LLVMModuleRef) -> *const c_char;
    fn LLVMSetDataLayout(module: LLVMModuleRef, layout: *const c_char);

    fn LLVMOrcCreateLLJITBuilder() -> LLVMOrcLLJITBuilderRef;
    fn LLVMOrcDisposeLLJITBuilder(builder: LLVMOrcLLJITBuilderRef);
    fn LLVMOrcJITTargetMachineBuilderDetectHost(
        result: *mut LLVMOrcJITTargetMachineBuilderRef,
    ) -> LLVMErrorRef;
    fn LLVMOrcLLJITBuilderSetJITTargetMachineBuilder(
        builder: LLVMOrcLLJITBuilderRef,
        jtmb: LLVMOrcJITTargetMachineBuilderRef,
    );
    fn LLVMOrcCreateLLJIT(
        result: *mut LLVMOrcLLJITRef,
        builder: LLVMOrcLLJITBuilderRef,
    ) -> LLVMErrorRef;
    fn LLVMCreatePassBuilderOptions() -> LLVMPassBuilderOptionsRef;
    fn LLVMDisposePassBuilderOptions(options: LLVMPassBuilderOptionsRef);
    fn LLVMRunPasses(
        module: LLVMModuleRef,
        passes: *const c_char,
        tm: LLVMTargetMachineRef,
        options: LLVMPassBuilderOptionsRef,
    ) -> LLVMErrorRef;
    fn LLVMOrcJITTargetMachineBuilderCreateFromTargetMachine(
        tm: LLVMTargetMachineRef,
    ) -> LLVMOrcJITTargetMachineBuilderRef;
    fn LLVMGetDefaultTargetTriple() -> *mut c_char;
    fn LLVMGetHostCPUName() -> *mut c_char;
    fn LLVMGetHostCPUFeatures() -> *mut c_char;
    fn LLVMGetTargetFromTriple(
        triple: *const c_char,
        target: *mut *mut c_void,
        error_message: *mut *mut c_char,
    ) -> c_int;
    fn LLVMCreateTargetMachine(
        target: *mut c_void,
        triple: *const c_char,
        cpu: *const c_char,
        features: *const c_char,
        level: c_int,
        reloc: c_int,
        code_model: c_int,
    ) -> LLVMTargetMachineRef;
    fn LLVMDisposeTargetMachine(tm: LLVMTargetMachineRef);
    fn LLVMOrcDisposeLLJIT(jit: LLVMOrcLLJITRef) -> LLVMErrorRef;
    fn LLVMOrcLLJITGetExecutionSession(jit: LLVMOrcLLJITRef) -> LLVMOrcExecutionSessionRef;
    fn LLVMOrcLLJITGetMainJITDylib(jit: LLVMOrcLLJITRef) -> LLVMOrcJITDylibRef;
    fn LLVMOrcLLJITGetGlobalPrefix(jit: LLVMOrcLLJITRef) -> c_char;
    fn LLVMOrcLLJITGetDataLayoutStr(jit: LLVMOrcLLJITRef) -> *const c_char;
    fn LLVMOrcCreateNewThreadSafeContextFromLLVMContext(
        context: LLVMContextRef,
    ) -> LLVMOrcThreadSafeContextRef;
    fn LLVMOrcDisposeThreadSafeContext(context: LLVMOrcThreadSafeContextRef);
    fn LLVMOrcCreateNewThreadSafeModule(
        module: LLVMModuleRef,
        context: LLVMOrcThreadSafeContextRef,
    ) -> LLVMOrcThreadSafeModuleRef;
    fn LLVMOrcLLJITAddLLVMIRModule(
        jit: LLVMOrcLLJITRef,
        dylib: LLVMOrcJITDylibRef,
        module: LLVMOrcThreadSafeModuleRef,
    ) -> LLVMErrorRef;
    fn LLVMOrcLLJITAddLLVMIRModuleWithRT(
        jit: LLVMOrcLLJITRef,
        tracker: LLVMOrcResourceTrackerRef,
        module: LLVMOrcThreadSafeModuleRef,
    ) -> LLVMErrorRef;
    fn LLVMOrcJITDylibCreateResourceTracker(dylib: LLVMOrcJITDylibRef) -> LLVMOrcResourceTrackerRef;
    fn LLVMOrcResourceTrackerRemove(tracker: LLVMOrcResourceTrackerRef) -> LLVMErrorRef;
    fn LLVMOrcReleaseResourceTracker(tracker: LLVMOrcResourceTrackerRef);
    fn LLVMOrcLLJITAddObjectFile(
        jit: LLVMOrcLLJITRef,
        dylib: LLVMOrcJITDylibRef,
        buffer: LLVMMemoryBufferRef,
    ) -> LLVMErrorRef;
    fn LLVMOrcLLJITLookup(
        jit: LLVMOrcLLJITRef,
        result: *mut u64,
        name: *const c_char,
    ) -> LLVMErrorRef;
    fn LLVMOrcCreateDynamicLibrarySearchGeneratorForProcess(
        result: *mut LLVMOrcDefinitionGeneratorRef,
        global_prefix: c_char,
        filter: *mut c_void,
        filter_ctx: *mut c_void,
    ) -> LLVMErrorRef;
    fn LLVMOrcCreateDynamicLibrarySearchGeneratorForPath(
        result: *mut LLVMOrcDefinitionGeneratorRef,
        file_name: *const c_char,
        global_prefix: c_char,
        filter: *mut c_void,
        filter_ctx: *mut c_void,
    ) -> LLVMErrorRef;
    fn LLVMOrcJITDylibAddGenerator(
        dylib: LLVMOrcJITDylibRef,
        generator: LLVMOrcDefinitionGeneratorRef,
    );

    fn LLVMGetErrorMessage(error: LLVMErrorRef) -> *mut c_char;
    fn LLVMDisposeErrorMessage(message: *mut c_char);
}

#[crate::grows_stack]
fn initialize_llvm() {
    static INIT: Once = Once::new();
    INIT.call_once(|| unsafe {
        #[cfg(target_arch = "aarch64")]
        {
            LLVMInitializeAArch64TargetInfo();
            LLVMInitializeAArch64Target();
            LLVMInitializeAArch64TargetMC();
            LLVMInitializeAArch64AsmPrinter();
            LLVMInitializeAArch64AsmParser();
        }
        #[cfg(target_arch = "x86_64")]
        {
            LLVMInitializeX86TargetInfo();
            LLVMInitializeX86Target();
            LLVMInitializeX86TargetMC();
            LLVMInitializeX86AsmPrinter();
            LLVMInitializeX86AsmParser();
        }
    });
}

unsafe fn take_error(error: LLVMErrorRef) -> Option<String> {
    if error.is_null() {
        return None;
    }
    let message = LLVMGetErrorMessage(error);
    let text = if message.is_null() {
        "LLVM ORC error".to_string()
    } else {
        let text = CStr::from_ptr(message).to_string_lossy().into_owned();
        LLVMDisposeErrorMessage(message);
        text
    };
    Some(text)
}

/// One embedded LLJIT instance. Code added to it stays alive until the
/// engine is dropped.
pub struct JitEngine {
    jit: LLVMOrcLLJITRef,
    context: LLVMOrcThreadSafeContextRef,
    llvm_context: LLVMContextRef,
    entry: Option<LLVMOrcResourceTrackerRef>,
    /// Whether this engine has enabled reclamation for a package object
    /// built with it (once per process, before any library code runs).
    reclaim_enabled: bool,
    /// Whether the package glue (`__apply`, the reclaim entry) is defined.
    package_glue: bool,
}

impl JitEngine {
    /// Create an engine for the host. `runtime` is a shared runtime library
    /// whose exported `cinch_*` symbols should resolve in JIT'd code.
    #[crate::grows_stack]
    pub fn new(runtime: Option<&Path>) -> Result<JitEngine> {
        initialize_llvm();
        unsafe {
            // Configure ORC LLJIT with a host-detected TargetMachineBuilder so
            // JIT-compiled code targets the exact live host CPU model and ISA
            // extensions (ArmAes/ArmPmull/ArmCrc32/AesNi/Avx2/etc.).
            let builder = LLVMOrcCreateLLJITBuilder();
            let mut jtmb: LLVMOrcJITTargetMachineBuilderRef = ptr::null_mut();
            let detect_err = LLVMOrcJITTargetMachineBuilderDetectHost(&mut jtmb);
            if let Some(message) = take_error(detect_err) {
                LLVMOrcDisposeLLJITBuilder(builder);
                return Err(Error::plain(format!("detect ORC host target: {message}")));
            }
            LLVMOrcLLJITBuilderSetJITTargetMachineBuilder(builder, jtmb);
            let mut jit = ptr::null_mut();
            let error = LLVMOrcCreateLLJIT(&mut jit, builder);
            if let Some(message) = take_error(error) {
                return Err(Error::plain(format!("create ORC LLJIT: {message}")));
            }
            let dylib = LLVMOrcLLJITGetMainJITDylib(jit);
            let prefix = LLVMOrcLLJITGetGlobalPrefix(jit);

            let mut process_generator = ptr::null_mut();
            let error = LLVMOrcCreateDynamicLibrarySearchGeneratorForProcess(
                &mut process_generator,
                prefix,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            if let Some(message) = take_error(error) {
                let _ = LLVMOrcDisposeLLJIT(jit);
                return Err(Error::plain(format!("ORC process symbols: {message}")));
            }
            LLVMOrcJITDylibAddGenerator(dylib, process_generator);

            if let Some(path) = runtime {
                let path = CString::new(path.to_string_lossy().as_bytes())
                    .map_err(|_| Error::plain("runtime path contains a NUL byte"))?;
                let mut library_generator = ptr::null_mut();
                let error = LLVMOrcCreateDynamicLibrarySearchGeneratorForPath(
                    &mut library_generator,
                    path.as_ptr(),
                    prefix,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
                if let Some(message) = take_error(error) {
                    let _ = LLVMOrcDisposeLLJIT(jit);
                    return Err(Error::plain(format!("ORC runtime symbols: {message}")));
                }
                LLVMOrcJITDylibAddGenerator(dylib, library_generator);
            }

            let llvm_context = LLVMContextCreate();
            let context = LLVMOrcCreateNewThreadSafeContextFromLLVMContext(llvm_context);
            Ok(JitEngine {
                jit,
                context,
                llvm_context,
                entry: None,
                reclaim_enabled: false,
                package_glue: false,
            })
        }
    }

    /// Add one textual LLVM module to the engine, optionally running LLVM's
    /// `-O3` optimization pipeline for the detected host CPU & ISA features
    /// so specialized primitives inline directly across callers.
    pub fn add_ir(&mut self, ir: &str, name: &str) -> Result<()> {
        let module = self.parse_ir(ir, name)?;
        self.optimize_module_for_host(module)?;
        unsafe {
            let module = LLVMOrcCreateNewThreadSafeModule(module, self.context);
            let dylib = LLVMOrcLLJITGetMainJITDylib(self.jit);
            let error = LLVMOrcLLJITAddLLVMIRModule(self.jit, dylib, module);
            if let Some(message) = take_error(error) {
                return Err(Error::plain(format!("add JIT module: {message}")));
            }
        }
        Ok(())
    }

    /// Run LLVM's `default<O3>` pass pipeline tuned for the live host CPU &
    /// ISA features before handing a module to ORC LLJIT.
    fn optimize_module_for_host(&self, module: LLVMModuleRef) -> Result<()> {
        unsafe {
            let triple = LLVMGetDefaultTargetTriple();
            let cpu = LLVMGetHostCPUName();
            let features = LLVMGetHostCPUFeatures();
            let mut target: *mut c_void = ptr::null_mut();
            let mut err_msg: *mut c_char = ptr::null_mut();
            let failed = LLVMGetTargetFromTriple(triple, &mut target, &mut err_msg);
            if failed != 0 {
                if !err_msg.is_null() {
                    LLVMDisposeMessage(err_msg);
                }
                LLVMDisposeMessage(triple);
                LLVMDisposeMessage(cpu);
                LLVMDisposeMessage(features);
                return Ok(());
            }
            // LLVMCodeGenLevelAggressive = 3, LLVMRelocDefault = 0, LLVMCodeModelJITDefault = 1
            let tm = LLVMCreateTargetMachine(target, triple, cpu, features, 3, 0, 1);
            LLVMDisposeMessage(triple);
            LLVMDisposeMessage(cpu);
            LLVMDisposeMessage(features);
            if tm.is_null() {
                return Ok(());
            }
            let opts = LLVMCreatePassBuilderOptions();
            let err = LLVMRunPasses(module, c"default<O3>".as_ptr(), tm, opts);
            LLVMDisposePassBuilderOptions(opts);
            LLVMDisposeTargetMachine(tm);
            if let Some(message) = take_error(err) {
                return Err(Error::plain(format!("JIT O3 optimize: {message}")));
            }
        }
        Ok(())
    }

    /// Install a live-replaceable function dispatch slot (see
    /// `crate::jit_specialize::build_replaceable_slot_ir`), returning the
    /// initial `LLVMOrcResourceTrackerRef` owning the initial implementation.
    pub fn install_replaceable_slot(
        &mut self,
        slot: &str,
        entry: &str,
        initial_target: &str,
        initial_ir: &str,
        ret_ty: &str,
        param_tys: &[&str],
    ) -> Result<LLVMOrcResourceTrackerRef> {
        let tracker = self.add_ir_tracked(initial_ir, &format!("{slot}-initial"))?;
        let slot_ir = crate::jit_specialize::build_replaceable_slot_ir(
            slot,
            entry,
            initial_target,
            ret_ty,
            param_tys,
        );
        self.add_ir(&slot_ir, &format!("{slot}-trampoline"))?;
        Ok(tracker)
    }

    /// Add one textual LLVM module owned by a fresh `LLVMOrcResourceTrackerRef`
    /// so it can later be replaced and freed cleanly.
    pub fn add_ir_tracked(
        &mut self,
        ir: &str,
        name: &str,
    ) -> Result<LLVMOrcResourceTrackerRef> {
        let module = self.parse_ir(ir, name)?;
        self.optimize_module_for_host(module)?;
        unsafe {
            let module = LLVMOrcCreateNewThreadSafeModule(module, self.context);
            let dylib = LLVMOrcLLJITGetMainJITDylib(self.jit);
            let tracker = LLVMOrcJITDylibCreateResourceTracker(dylib);
            let error = LLVMOrcLLJITAddLLVMIRModuleWithRT(self.jit, tracker, module);
            if let Some(message) = take_error(error) {
                LLVMOrcReleaseResourceTracker(tracker);
                return Err(Error::plain(format!("add tracked JIT module: {message}")));
            }
            Ok(tracker)
        }
    }

    /// Live-replace an active dispatch slot with a newly compiled host-ISA
    /// specialized LLVM IR module (`new_symbol`), atomically swapping the
    /// slot pointer via `@__cinch_isa_swap_<slot>` and retiring `previous_rt`.
    pub fn replace_with_specialized(
        &mut self,
        slot: &str,
        previous_rt: Option<LLVMOrcResourceTrackerRef>,
        specialized_ir: &str,
        new_symbol: &str,
    ) -> Result<LLVMOrcResourceTrackerRef> {
        let next_rt = self.add_ir_tracked(specialized_ir, &format!("{slot}-specialized"))?;
        let next_addr = self.lookup(new_symbol)?;
        let swap_sym = crate::jit_specialize::swap_symbol_name(slot);
        let swap_addr = self.lookup(&swap_sym)?;
        let swap_fn: extern "C" fn(*mut c_void) -> *mut c_void =
            unsafe { std::mem::transmute(swap_addr) };
        let _prev_ptr = swap_fn(next_addr as *mut c_void);
        if let Some(old) = previous_rt {
            unsafe {
                let err = LLVMOrcResourceTrackerRemove(old);
                LLVMOrcReleaseResourceTracker(old);
                if let Some(message) = take_error(err) {
                    return Err(Error::plain(format!(
                        "retire previous JIT implementation: {message}"
                    )));
                }
            }
        }
        Ok(next_rt)
    }

    fn parse_ir(&self, ir: &str, name: &str) -> Result<LLVMModuleRef> {
        unsafe {
            let module_name =
                CString::new(name).map_err(|_| Error::plain("module name contains a NUL byte"))?;
            let buffer = LLVMCreateMemoryBufferWithMemoryRangeCopy(
                ir.as_ptr().cast(),
                ir.len(),
                module_name.as_ptr(),
            );
            if buffer.is_null() {
                return Err(Error::plain("LLVM could not allocate the IR buffer"));
            }
            let mut module = ptr::null_mut();
            let mut message = ptr::null_mut();
            // The ThreadSafeContext owns the LLVMContext; its pointer remains
            // valid for parsing and for the ThreadSafeModule.
            let failed = LLVMParseIRInContext(self.llvm_context, buffer, &mut module, &mut message);
            if failed != 0 {
                let text = if message.is_null() {
                    "LLVM IR parse failed".to_string()
                } else {
                    let text = CStr::from_ptr(message).to_string_lossy().into_owned();
                    LLVMDisposeMessage(message);
                    text
                };
                return Err(Error::plain(format!("parse LLVM IR: {text}")));
            }
            #[cfg(all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))]
            {
                // Cinch's emitters omit LLVM's natural function pointer
                // alignment for AArch64. Accept only that exact difference.
                let layout = CStr::from_ptr(LLVMGetDataLayoutStr(module)).to_bytes();
                let host = LLVMOrcLLJITGetDataLayoutStr(self.jit);
                if CStr::from_ptr(host).to_bytes().strip_suffix(b"-Fn32") == Some(layout) {
                    LLVMSetDataLayout(module, host);
                }
            }
            Ok(module)
        }
    }

    /// Replace the native frontend's program while retaining its dependency object.
    /// The caller must stop using the old `main` address before replacing it.
    pub(crate) fn replace_entry(&mut self, ir: &str) -> Result<(u64, u64)> {
        unsafe {
            if let Some(previous) = self.entry.take() {
                let error = LLVMOrcResourceTrackerRemove(previous);
                LLVMOrcReleaseResourceTracker(previous);
                if let Some(message) = take_error(error) {
                    return Err(Error::plain(format!("remove previous JIT program: {message}")));
                }
            }
            let module = self.parse_ir(ir, "cinch-native")?;
            // The dependency object binds __apply to the permanent trampoline.
            // LLVM keeps calls within this module pointing directly at its body.
            let apply = LLVMGetNamedFunction(module, c"__apply".as_ptr());
            if apply.is_null() {
                LLVMDisposeModule(module);
                return Err(Error::plain("native JIT program has no closure dispatcher"));
            }
            let name = c"__cinch_native_apply";
            LLVMSetValueName2(apply, name.as_ptr(), name.to_bytes().len());
            let module = LLVMOrcCreateNewThreadSafeModule(module, self.context);
            let dylib = LLVMOrcLLJITGetMainJITDylib(self.jit);
            let tracker = LLVMOrcJITDylibCreateResourceTracker(dylib);
            self.entry = Some(tracker);
            let error = LLVMOrcLLJITAddLLVMIRModuleWithRT(self.jit, tracker, module);
            if let Some(message) = take_error(error) {
                return Err(Error::plain(format!("add native JIT program: {message}")));
            }
        }
        Ok((self.lookup("main")?, self.lookup("__cinch_native_apply")?))
    }

    /// Add one native object file to the engine's main JIT dylib.
    ///
    /// The bytes move into LLVM; this wrapper owns the memory buffer on
    /// every path and reports LLVM's own diagnostic when the file cannot be
    /// read or the object cannot be loaded (a foreign target, a malformed
    /// object, or a symbol that collides with one already in the dylib).
    pub fn add_object_file(&mut self, path: &Path) -> Result<()> {
        let c_path = CString::new(path.to_string_lossy().as_bytes())
            .map_err(|_| Error::plain(format!("{}: path contains a NUL byte", path.display())))?;
        unsafe {
            let mut buffer = ptr::null_mut();
            let mut message = ptr::null_mut();
            let failed = LLVMCreateMemoryBufferWithContentsOfFile(
                c_path.as_ptr(),
                &mut buffer,
                &mut message,
            );
            if failed != 0 {
                let text = if message.is_null() {
                    "cannot read the object file".to_string()
                } else {
                    let text = CStr::from_ptr(message).to_string_lossy().into_owned();
                    LLVMDisposeMessage(message);
                    text
                };
                return Err(Error::plain(format!("{}: {text}", path.display())));
            }
            // The buffer's ownership transfers to LLVM even when the add
            // fails, so neither branch disposes it here.
            let dylib = LLVMOrcLLJITGetMainJITDylib(self.jit);
            let error = LLVMOrcLLJITAddObjectFile(self.jit, dylib, buffer);
            if let Some(message) = take_error(error) {
                return Err(Error::plain(format!(
                    "{}: add object file: {message}",
                    path.display()
                )));
            }
            Ok(())
        }
    }

    /// Add one installed package object (`package.o` beside its
    /// `build/package.cpk`).
    ///
    /// The manifest is validated against this host's native profile and the
    /// object bytes before anything enters the engine. Blocks describe
    /// themselves (`design/self-describing-blocks.md`), so nothing is
    /// registered: the object only needs reclamation enabled when it was
    /// built with it, exactly as a native consumer's `main` does. The
    /// returned inventory names the units the object defines, with their
    /// physical arities.
    pub fn add_package_object(&mut self, object: &Path) -> Result<PackageObject> {
        let abi = read_package_abi(object)?;
        if !self.package_glue {
            self.add_ir(&package_glue_ir(), "package-glue")?;
            self.package_glue = true;
        }
        self.add_object_file(object)?;
        if abi.reclaim && !self.reclaim_enabled {
            self.call_void("cinch_jit_enable_reclaim")?;
            self.reclaim_enabled = true;
        }
        Ok(PackageObject {
            object: object.to_path_buf(),
            units: abi.units,
        })
    }

    /// Add a package object the root package object depends on. Dependency
    /// objects are linked before the root so their external symbols resolve.
    pub fn add_package_object_dependency(&mut self, object: &Path) -> Result<PackageObject> {
        let abi = read_package_abi(object)?;
        self.add_object_file(object)?;
        Ok(PackageObject {
            object: object.to_path_buf(),
            units: abi.units,
        })
    }

    /// Resolve a symbol in the main JIT dylib.
    pub fn lookup(&self, name: &str) -> Result<u64> {
        let name =
            CString::new(name).map_err(|_| Error::plain("symbol name contains a NUL byte"))?;
        unsafe {
            let mut address = 0u64;
            let error = LLVMOrcLLJITLookup(self.jit, &mut address, name.as_ptr());
            if let Some(message) = take_error(error) {
                return Err(Error::plain(format!("JIT lookup {name:?}: {message}")));
            }
            Ok(address)
        }
    }

    /// Call a JIT'd `() -> i64` function.
    pub fn call_i64(&self, name: &str) -> Result<i64> {
        let address = self.lookup(name)?;
        let function: extern "C" fn() -> i64 = unsafe { std::mem::transmute(address) };
        Ok(function())
    }

    /// Call a JIT'd `() -> ()` function.
    pub fn call_void(&self, name: &str) -> Result<()> {
        let address = self.lookup(name)?;
        let function: extern "C" fn() = unsafe { std::mem::transmute(address) };
        function();
        Ok(())
    }

    /// Call a JIT'd C `main`. The generated Cinch entry uses the ordinary
    /// C signature and captures its command line through `cinch_argv_init`.
    pub fn call_main(&self) -> Result<i32> {
        let address = self.lookup("main")?;
        let function: extern "C" fn(c_int, *const *const c_char) -> c_int =
            unsafe { std::mem::transmute(address) };
        Ok(function(0, ptr::null()))
    }
}

impl Drop for JitEngine {
    fn drop(&mut self) {
        unsafe {
            if let Some(entry) = self.entry.take() {
                LLVMOrcReleaseResourceTracker(entry);
            }
            if !self.jit.is_null() {
                let _ = LLVMOrcDisposeLLJIT(self.jit);
            }
            if !self.context.is_null() {
                LLVMOrcDisposeThreadSafeContext(self.context);
            }
        }
    }
}

/// One installed package object added to a [`JitEngine`]: the units its
/// physical manifest defines, with their arities.
pub struct PackageObject {
    pub object: PathBuf,
    pub units: BTreeMap<String, usize>,
}

/// The parts of an installed object's physical manifest the JIT consumes.
struct PackageAbi {
    units: BTreeMap<String, usize>,
    reclaim: bool,
}

fn manifest_error(path: &Path, detail: impl std::fmt::Display) -> Error {
    Error::plain(format!("{}: {detail}", path.display()))
}

/// Read and validate an installed package object's ABI manifest.
///
/// The checks reject an object this host cannot execute: a different target
/// triple, runtime ABI, word size, endianness, or ownership mode. The
/// recorded object content hash must also match the bytes on disk, so a
/// stale manifest never describes newer code.
fn read_package_abi(object: &Path) -> Result<PackageAbi> {
    let manifest_path = crate::driver::package_execution_path(object);
    let (parsed, mut contracts) = crate::package_interfaces::read_abi_and_identities(&manifest_path)?;
    let fields = parsed
        .as_object()
        .map_err(|e| manifest_error(&manifest_path, e))?;
    let number = |key: &str| -> Result<u64> {
        let value = fields
            .get(key)
            .ok_or_else(|| manifest_error(&manifest_path, format!("missing {key}")))?;
        value
            .as_num()
            .map_err(|e| manifest_error(&manifest_path, format!("{key}: {e}")))
    };
    let string = |key: &str| -> Result<&str> {
        let value = fields
            .get(key)
            .ok_or_else(|| manifest_error(&manifest_path, format!("missing {key}")))?;
        value
            .as_str()
            .map_err(|e| manifest_error(&manifest_path, format!("{key}: {e}")))
    };
    let profile = crate::core::TargetProfile::native();
    if number("schema")? != 1 {
        return Err(manifest_error(
            &manifest_path,
            "unsupported object manifest schema",
        ));
    }
    if string("kind")? != "package-execution"
        || object.file_name().and_then(|name| name.to_str()) != Some(string("object")?)
    {
        return Err(manifest_error(
            &manifest_path,
            "invalid package execution interface for this object",
        ));
    }
    if number("runtime_abi")? != u64::from(crate::interface::RUNTIME_ABI_VERSION) {
        return Err(manifest_error(
            &manifest_path,
            format!(
                "runtime ABI {} does not match this compiler's {}",
                number("runtime_abi")?,
                crate::interface::RUNTIME_ABI_VERSION
            ),
        ));
    }
    if string("target")? != profile.triple {
        return Err(manifest_error(
            &manifest_path,
            format!(
                "target {} is not this host's {}",
                string("target")?,
                profile.triple
            ),
        ));
    }
    if number("word_size")? != u64::from(profile.word_size) {
        return Err(manifest_error(
            &manifest_path,
            format!(
                "word size {} is not this host's {}",
                number("word_size")?,
                profile.word_size
            ),
        ));
    }
    if string("endian")? != profile.endian {
        return Err(manifest_error(
            &manifest_path,
            format!(
                "endianness {} is not this host's {}",
                string("endian")?,
                profile.endian
            ),
        ));
    }
    let reclaim = fields
        .get("reclaim")
        .ok_or_else(|| manifest_error(&manifest_path, "missing reclaim"))?
        .as_bool()
        .map_err(|e| manifest_error(&manifest_path, format!("reclaim: {e}")))?;
    if reclaim != profile.reclaim {
        return Err(manifest_error(
            &manifest_path,
            format!(
                "object reclamation mode ({reclaim}) does not match this profile's ({})",
                profile.reclaim
            ),
        ));
    }
    let bytes = std::fs::read(object).map_err(|e| manifest_error(object, e))?;
    let recorded: u64 = string("object_content_hash")?
        .parse()
        .map_err(|_| manifest_error(&manifest_path, "object_content_hash is not a number"))?;
    let actual: u64 = crate::interface::content_hash_bytes(&bytes)
        .parse()
        .expect("content hash is decimal");
    if recorded != actual {
        return Err(manifest_error(
            &manifest_path,
            "recorded object content hash does not match the object bytes",
        ));
    }
    let units = fields
        .get("units")
        .ok_or_else(|| manifest_error(&manifest_path, "missing units"))?
        .as_array()
        .map_err(|e| manifest_error(&manifest_path, format!("units: {e}")))?;
    let mut inventory = BTreeMap::new();
    for unit in units {
        let unit = unit
            .as_object()
            .map_err(|e| manifest_error(&manifest_path, format!("units: {e}")))?;
        let symbol = unit
            .get("symbol")
            .ok_or_else(|| manifest_error(&manifest_path, "unit without a symbol"))?
            .as_str()
            .map_err(|e| manifest_error(&manifest_path, format!("unit symbol: {e}")))?;
        let arity = unit
            .get("arity")
            .ok_or_else(|| manifest_error(&manifest_path, "unit without an arity"))?
            .as_num()
            .map_err(|e| manifest_error(&manifest_path, format!("unit arity: {e}")))?;
        let arity = usize::try_from(arity).map_err(|_| {
            manifest_error(&manifest_path, format!("unit {symbol}: arity is too large"))
        })?;
        inventory.insert(symbol.to_string(), arity);
    }
    match fields.get("self_describing").map(|v| v.as_bool()) {
        Some(Ok(true)) => {}
        _ => {
            return Err(manifest_error(
                &manifest_path,
                "the object predates self-describing blocks (runtime_abi 10)",
            ))
        }
    }
    let rows = fields.get("interface_refs")
        .ok_or_else(|| manifest_error(&manifest_path, "missing interface references"))?
        .as_array()
        .map_err(|e| manifest_error(&manifest_path, format!("interfaces: {e}")))?;
    for row in rows {
        let row = row.as_object().map_err(|e| manifest_error(&manifest_path, e))?;
        let module = row.get("module").and_then(|name| name.as_str().ok())
            .ok_or_else(|| manifest_error(&manifest_path, "interface without a module name"))?;
        let hash = row.get("iface_hash").and_then(|hash| hash.as_str().ok())
            .ok_or_else(|| manifest_error(&manifest_path, "interface without an identity"))?;
        if !contracts.remove(module).is_some_and(|(abi, found)| {
            abi == crate::interface::RUNTIME_ABI_VERSION && found == hash
        }) {
            return Err(manifest_error(&manifest_path, format!("packed contract does not match interface {module}")));
        }
    }
    if !contracts.is_empty() {
        return Err(manifest_error(&manifest_path, "object does not declare every packed interface"));
    }
    Ok(PackageAbi { units: inventory, reclaim })
}

/// The consumer's `__apply`: the closure dispatch `codegen::APPLY_DEF`
/// emits into every ordinary executable. A package object deliberately
/// leaves this symbol to its consumer, so a JIT session that loads one
/// defines the same stub here before the object enters the dylib.
const APPLY_DEF: &str = "\
define i64 @__apply(i64 %f, i64 %argc, ptr %argv) {
entry:
  %self = inttoptr i64 %f to ptr
  %cp = getelementptr inbounds i8, ptr %self, i64 0
  %cw = load i64, ptr %cp
  %code = inttoptr i64 %cw to ptr
  %r = call i64 %code(ptr %self, i64 %argc, ptr %argv)
  ret i64 %r
}

";

/// The module a JIT session provides beside its first package object: the
/// consumer's `__apply`, and an external entry that turns counting on.
fn package_glue_ir() -> String {
    format!(
        "{apply}declare void @cinch_reclaim_enable()\n\
         define void @cinch_jit_enable_reclaim() {{\n\
         entry:\n  call void @cinch_reclaim_enable()\n  ret void\n}}\n",
        apply = APPLY_DEF
    )
}

/// Run a textual LLVM module's `main` against a runtime dylib.
#[cfg(feature = "jit")]
pub fn run_main(ir: &str, runtime: &Path) -> Result<i32> {
    // Executable IR that counts references carries a private
    // `__cinch_reclaim_init` constructor, and ORC does not run
    // `llvm.global_ctors` automatically. Expose a tiny external installer
    // and call it once, before any generated code runs.
    let install = ir.contains("@__cinch_reclaim_init");
    let ir = if install {
        format!(
            "{ir}\ndefine void @cinch_jit_install_reclaim() {{\nentry:\n  call void @__cinch_reclaim_init()\n  ret void\n}}\n"
        )
    } else {
        ir.to_string()
    };
    let mut engine = JitEngine::new(Some(runtime))?;
    engine.add_ir(&ir, "cinch-jit")?;
    if install {
        engine.call_void("cinch_jit_install_reclaim")?;
    }
    engine.call_main()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn embedded_orc_runs_a_module() {
        let mut engine = JitEngine::new(None).expect("JIT engine");
        engine
            .add_ir(
                "define i64 @answer() {\nentry:\n  ret i64 42\n}\n",
                "answer",
            )
            .expect("add module");
        assert_eq!(engine.call_i64("answer").expect("call answer"), 42);
    }

    /// Standard base64, which is how a registry bundle carries its files.
    fn base64(bytes: &[u8]) -> String {
        const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let b = [
                chunk[0],
                chunk.get(1).copied().unwrap_or(0),
                chunk.get(2).copied().unwrap_or(0),
            ];
            let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | (b[2] as u32);
            out.push(A[(n >> 18) as usize & 63] as char);
            out.push(A[(n >> 12) as usize & 63] as char);
            out.push(if chunk.len() > 1 {
                A[(n >> 6) as usize & 63] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                A[n as usize & 63] as char
            } else {
                '='
            });
        }
        out
    }

    /// The package identity `install_bundle` rechecks: SHA-256 over the
    /// canonical manifest and the sorted file rows.
    fn package_identity(manifest: &serde_json::Value, source: &[u8]) -> String {
        package_identity_files(manifest, &[("Library.cinch", source)])
    }

    fn package_identity_files(manifest: &serde_json::Value, files: &[(&str, &[u8])]) -> String {
        let text = serde_json::to_string(manifest).expect("manifest JSON");
        let manifest = crate::interface::parse_json(&text)
            .expect("canonical manifest")
            .to_canonical_string();
        let mut rows = files
            .iter()
            .map(|(path, source)| {
                let mut file = Sha256::new();
                file.update(source);
                let hash: String = file
                    .finalize()
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect();
                format!("{path}\t{hash}")
            })
            .collect::<Vec<_>>();
        rows.sort();
        let mut identity = Sha256::new();
        identity.update(format!("package\n{manifest}\n{}", rows.join("\n")).as_bytes());
        let digest: String = identity
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        format!("sha256:{digest}")
    }

    #[test]
    fn installed_package_object_loads_and_runs_a_unit() {
        // The install path drives the ordinary checker and code generator,
        // which recurse deeply on the embedded prelude.
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                use serde_json::json;
                // The registry install path writes `package.o` and its
                // execution interface, so build the object the
                // same way `cinch pkg add` does rather than fabricating one.
                let project = tempfile::tempdir().expect("project");
                // `boxed` allocates a constructor, so the call proves the
                // recorded layout prefix was registered, not merely read.
                let source = b"module Library where\n  data Box where\n    Box :: Int -> Box\n  value :: Int\n  value = 42\n  boxed :: Box\n  boxed = Box 42\n";
                let manifest = json!({
                    "schema": 2,
                    "name": "acme/library",
                    "version": "0.1.0",
                    "modules": [{"name": "Library", "path": "Library.cinch"}],
                    "order": ["Library"],
                });
                let package_id = package_identity(&manifest, source);
                let bundle = json!({
                    "schema": 1,
                    "manifest": manifest,
                    "files": {"Library.cinch": base64(source)},
                    "visibility": "public",
                });
                let installed = crate::pkg::install_bundle(
                    project.path(),
                    "http://registry.local",
                    &package_id,
                    &bundle,
                    None,
                    None,
                )
                .expect("install package bundle");
                assert!(installed.object.exists(), "install writes package.o");
                assert_eq!(installed.abi, installed.interfaces.join("package.cpk"));
                assert!(installed.abi.is_file());
                let old_sidecar = installed.object.with_extension("abi.json");
                assert!(!old_sidecar.exists());
                std::fs::rename(&installed.abi, &old_sidecar).unwrap();
                assert!(read_package_abi(&installed.object).is_err());
                std::fs::rename(&old_sidecar, &installed.abi).unwrap();

                let runtime = crate::driver::ensure_runtime_dylib().expect("runtime dylib");
                let mut engine = JitEngine::new(Some(&runtime)).expect("JIT engine");
                let package = engine
                    .add_package_object(&installed.object)
                    .expect("load installed package object");
                assert_eq!(package.units.get("Library.value"), Some(&0));
                // `value :: Int` is the runtime word `42 << 1 | 1`; looking up
                // and calling the unit is the ABI's zero-arity form.
                assert_eq!(engine.call_i64("Library.value").expect("call unit"), 85);
                // A constructor block's word addresses its payload, whose
                // first word here is the same immediate. Allocation consults
                // the registered descriptor table, so this call fails if the
                // recorded prefix was not installed first.
                let boxed = engine.call_i64("Library.boxed").expect("call allocating unit") as u64;
                assert_eq!(unsafe { *(boxed as *const u64) }, 85);
            })
            .expect("test thread")
            .join()
            .expect("test thread result");
    }

    #[test]
    fn cross_object_references_resolve_in_one_jit_engine() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                use serde_json::json;
                let project = tempfile::tempdir().expect("project");
                let base_source = b"module Base where\n  value :: Int\n  value = 7\n";
                let base_manifest = json!({
                    "schema": 2,
                    "name": "acme/base",
                    "version": "0.1.0",
                    "modules": [{"name": "Base", "path": "Base.cinch"}],
                    "order": ["Base"],
                });
                let base_id =
                    package_identity_files(&base_manifest, &[("Base.cinch", base_source)]);
                let base_bundle = json!({
                    "schema": 1,
                    "manifest": base_manifest,
                    "files": {"Base.cinch": base64(base_source)},
                    "visibility": "public",
                });
                let base_installed = crate::pkg::install_bundle(
                    project.path(),
                    "http://registry.local",
                    &base_id,
                    &base_bundle,
                    None,
                    None,
                )
                .expect("install base");
                let top_source =
                    b"module Top where\n  import Base\n  answer :: Int\n  answer = value + 1\n";
                let top_manifest = json!({
                    "schema": 2,
                    "name": "acme/top",
                    "version": "0.1.0",
                    "modules": [{"name": "Top", "path": "Top.cinch"}],
                    "order": ["Top"],
                });
                let top_id = package_identity_files(&top_manifest, &[("Top.cinch", top_source)]);
                let top_bundle = json!({
                    "schema": 1,
                    "manifest": top_manifest,
                    "files": {"Top.cinch": base64(top_source)},
                    "visibility": "public",
                });
                let top_installed = crate::pkg::install_bundle(
                    project.path(),
                    "http://registry.local",
                    &top_id,
                    &top_bundle,
                    None,
                    None,
                )
                .expect("install top");
                let runtime = crate::driver::ensure_runtime_dylib().expect("runtime dylib");
                let mut engine = JitEngine::new(Some(&runtime)).expect("JIT engine");
                let base_object = engine
                    .add_package_object_dependency(&base_installed.object)
                    .expect("load base object");
                assert!(base_object.units.contains_key("Base.value"));
                let top_object = engine
                    .add_package_object(&top_installed.object)
                    .expect("load top object");
                assert!(top_object.units.contains_key("Top.answer"));
                assert!(
                    top_object
                        .units
                        .keys()
                        .all(|symbol| symbol.starts_with("Top.") || symbol.starts_with("cinch.")),
                    "top object must not bundle Base: {:?}",
                    top_object.units
                );
                assert_eq!(engine.call_i64("Top.answer").expect("call Top.answer"), 17);
            })
            .expect("test thread")
            .join()
            .expect("test thread result");
    }
}
