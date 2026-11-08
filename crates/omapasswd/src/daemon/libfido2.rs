//! Chaves FIDO2 USB e NFC pela libfido2, carregada em tempo de execução: sem
//! a biblioteca o daemon funciona normalmente e explica o que falta quando o
//! usuário tenta usar uma chave de segurança.

use std::ffi::{CStr, CString, c_char, c_int, c_uchar, c_void};
use std::sync::OnceLock;

use libloading::Library;
use omapasswd_core::crypto::fido::{
    Assertion, Authenticator, FidoError, GetAssertion, MakeCredential, NewCredential, unwrap_cbor_bytes,
};
use zeroize::Zeroizing;

const FIDO_OK: c_int = 0;
const FIDO_EXT_HMAC_SECRET: c_int = 0x01;
const FIDO_OPT_TRUE: c_int = 2;
const COSE_ES256: c_int = -7;
const MAX_DEVICES: usize = 16;

type P = *mut c_void;

macro_rules! api {
    ($($name:ident : fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Api {
            _lib: Library,
            $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
        }

        impl Api {
            fn load() -> Option<Api> {
                // SAFETY: a libfido2 é uma biblioteca C comum, sem construtores
                // com efeitos colaterais; os tipos abaixo seguem o fido.h.
                unsafe {
                    let lib = Library::new("libfido2.so.1").ok()?;
                    $(let $name = *lib.get::<unsafe extern "C" fn($($arg),*) $(-> $ret)?>(
                        concat!(stringify!($name), "\0").as_bytes()).ok()?;)*
                    Some(Api { _lib: lib, $($name,)* })
                }
            }
        }
    };
}

api! {
    fido_init: fn(c_int);
    fido_strerr: fn(c_int) -> *const c_char;
    fido_dev_info_new: fn(usize) -> P;
    fido_dev_info_manifest: fn(P, usize, *mut usize) -> c_int;
    fido_dev_info_ptr: fn(P, usize) -> P;
    fido_dev_info_path: fn(P) -> *const c_char;
    fido_dev_info_free: fn(*mut P, usize);
    fido_dev_new: fn() -> P;
    fido_dev_open: fn(P, *const c_char) -> c_int;
    fido_dev_close: fn(P) -> c_int;
    fido_dev_free: fn(*mut P);
    fido_cbor_info_new: fn() -> P;
    fido_dev_get_cbor_info: fn(P, P) -> c_int;
    fido_cbor_info_extensions_ptr: fn(P) -> *const *const c_char;
    fido_cbor_info_extensions_len: fn(P) -> usize;
    fido_cbor_info_free: fn(*mut P);
    fido_cred_new: fn() -> P;
    fido_cred_free: fn(*mut P);
    fido_cred_set_type: fn(P, c_int) -> c_int;
    fido_cred_set_clientdata_hash: fn(P, *const c_uchar, usize) -> c_int;
    fido_cred_set_rp: fn(P, *const c_char, *const c_char) -> c_int;
    fido_cred_set_user: fn(P, *const c_uchar, usize, *const c_char, *const c_char, *const c_char) -> c_int;
    fido_cred_set_extensions: fn(P, c_int) -> c_int;
    fido_cred_set_uv: fn(P, c_int) -> c_int;
    fido_dev_make_cred: fn(P, P, *const c_char) -> c_int;
    fido_cred_id_ptr: fn(P) -> *const c_uchar;
    fido_cred_id_len: fn(P) -> usize;
    fido_cred_authdata_ptr: fn(P) -> *const c_uchar;
    fido_cred_authdata_len: fn(P) -> usize;
    fido_assert_new: fn() -> P;
    fido_assert_free: fn(*mut P);
    fido_assert_set_rp: fn(P, *const c_char) -> c_int;
    fido_assert_set_clientdata_hash: fn(P, *const c_uchar, usize) -> c_int;
    fido_assert_allow_cred: fn(P, *const c_uchar, usize) -> c_int;
    fido_assert_set_extensions: fn(P, c_int) -> c_int;
    fido_assert_set_hmac_salt: fn(P, *const c_uchar, usize) -> c_int;
    fido_assert_set_uv: fn(P, c_int) -> c_int;
    fido_dev_get_assert: fn(P, P, *const c_char) -> c_int;
    fido_assert_count: fn(P) -> usize;
    fido_assert_id_ptr: fn(P, usize) -> *const c_uchar;
    fido_assert_id_len: fn(P, usize) -> usize;
    fido_assert_authdata_ptr: fn(P, usize) -> *const c_uchar;
    fido_assert_authdata_len: fn(P, usize) -> usize;
    fido_assert_sig_ptr: fn(P, usize) -> *const c_uchar;
    fido_assert_sig_len: fn(P, usize) -> usize;
    fido_assert_hmac_secret_ptr: fn(P, usize) -> *const c_uchar;
    fido_assert_hmac_secret_len: fn(P, usize) -> usize;
    fido_assert_user_id_ptr: fn(P, usize) -> *const c_uchar;
    fido_assert_user_id_len: fn(P, usize) -> usize;
}

/// Bytes de um par ponteiro/tamanho devolvido pela libfido2.
///
/// # Safety
/// `ptr` aponta para `len` bytes válidos (ou é nulo).
unsafe fn bytes(ptr: *const c_uchar, len: usize) -> Vec<u8> {
    if ptr.is_null() || len == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec() }
}

#[derive(Default)]
pub struct Libfido2 {
    api: OnceLock<Option<Api>>,
}

// SAFETY: as funções da libfido2 usadas aqui não guardam estado global além
// do `fido_init`; cada operação cria e libera os próprios objetos.
unsafe impl Send for Libfido2 {}
unsafe impl Sync for Libfido2 {}

impl Libfido2 {
    fn api(&self) -> Result<&Api, FidoError> {
        self.api
            .get_or_init(|| {
                let api = Api::load()?;
                // SAFETY: inicialização da biblioteca, sem flags.
                unsafe { (api.fido_init)(0) };
                Some(api)
            })
            .as_ref()
            .ok_or(FidoError::Unavailable)
    }

    fn error(api: &Api, code: c_int) -> FidoError {
        match code {
            0x31 => FidoError::PinInvalid,
            0x32 | 0x34 => FidoError::PinBlocked,
            0x35 => FidoError::PinNotSet,
            0x36 => FidoError::PinRequired,
            0x2e => FidoError::NoCredential,
            0x2f | 0x3a => FidoError::Timeout,
            0x27 | 0x2d => FidoError::Denied,
            0x16 => FidoError::NoHmacSecret,
            _ => {
                // SAFETY: fido_strerr devolve uma string estática.
                let msg = unsafe { CStr::from_ptr((api.fido_strerr)(code)) }.to_string_lossy().into_owned();
                FidoError::Other(msg)
            }
        }
    }

    fn paths(api: &Api) -> Vec<CString> {
        // SAFETY: a lista é criada, lida e liberada aqui.
        unsafe {
            let mut list = (api.fido_dev_info_new)(MAX_DEVICES);
            if list.is_null() {
                return Vec::new();
            }
            let mut n = 0usize;
            let mut out = Vec::new();
            if (api.fido_dev_info_manifest)(list, MAX_DEVICES, &mut n) == FIDO_OK {
                for i in 0..n {
                    let info = (api.fido_dev_info_ptr)(list, i);
                    let path = (api.fido_dev_info_path)(info);
                    if !path.is_null() {
                        out.push(CStr::from_ptr(path).to_owned());
                    }
                }
            }
            (api.fido_dev_info_free)(&mut list, MAX_DEVICES);
            out
        }
    }

    /// Abre um dispositivo; a função recebe o handle e o fecha depois.
    fn with_device<T>(api: &Api, path: &CStr, f: impl FnOnce(P) -> T) -> Result<T, FidoError> {
        // SAFETY: handle criado, usado e liberado aqui.
        unsafe {
            let mut dev = (api.fido_dev_new)();
            if dev.is_null() {
                return Err(FidoError::Other("sem memória".into()));
            }
            let r = (api.fido_dev_open)(dev, path.as_ptr());
            if r != FIDO_OK {
                (api.fido_dev_free)(&mut dev);
                return Err(Self::error(api, r));
            }
            let out = f(dev);
            (api.fido_dev_close)(dev);
            (api.fido_dev_free)(&mut dev);
            Ok(out)
        }
    }

    fn supports_hmac_secret(api: &Api, dev: P) -> bool {
        // SAFETY: objeto de informação criado e liberado aqui.
        unsafe {
            let mut info = (api.fido_cbor_info_new)();
            let mut found = false;
            if (api.fido_dev_get_cbor_info)(dev, info) == FIDO_OK {
                let ptr = (api.fido_cbor_info_extensions_ptr)(info);
                for i in 0..(api.fido_cbor_info_extensions_len)(info) {
                    if CStr::from_ptr(*ptr.add(i)).to_bytes() == b"hmac-secret" {
                        found = true;
                    }
                }
            }
            (api.fido_cbor_info_free)(&mut info);
            found
        }
    }
}

fn cstring(s: &str) -> Result<CString, FidoError> {
    CString::new(s).map_err(|_| FidoError::Other("texto com byte nulo".into()))
}

fn pin_ptr(pin: &Option<CString>) -> *const c_char {
    pin.as_ref().map_or(std::ptr::null(), |p| p.as_ptr())
}

fn pin(p: &Option<String>) -> Result<Option<CString>, FidoError> {
    p.as_deref().filter(|p| !p.is_empty()).map(cstring).transpose()
}

impl Authenticator for Libfido2 {
    fn devices(&self) -> Result<usize, FidoError> {
        Ok(Self::paths(self.api()?).len())
    }

    fn make_credential(&self, req: &MakeCredential) -> Result<NewCredential, FidoError> {
        let api = self.api()?;
        let paths = Self::paths(api);
        if paths.is_empty() {
            return Err(FidoError::NoDevice);
        }
        let rp = cstring(&req.rp_id)?;
        let name = cstring(&req.user_name)?;
        let pin = pin(&req.pin)?;
        let mut last = FidoError::NoHmacSecret;
        for path in &paths {
            let r = Self::with_device(api, path, |dev| {
                if !Self::supports_hmac_secret(api, dev) {
                    return Err(FidoError::NoHmacSecret);
                }
                // SAFETY: credencial criada, preenchida, usada e liberada aqui;
                // os ponteiros passados vivem até o fim do bloco.
                unsafe {
                    let mut cred = (api.fido_cred_new)();
                    let mut r = (api.fido_cred_set_type)(cred, COSE_ES256);
                    let h = &req.client_data_hash;
                    r |= (api.fido_cred_set_clientdata_hash)(cred, h.as_ptr(), h.len());
                    r |= (api.fido_cred_set_rp)(cred, rp.as_ptr(), c"omapasswd".as_ptr());
                    r |= (api.fido_cred_set_user)(
                        cred,
                        req.user_id.as_ptr(),
                        req.user_id.len(),
                        name.as_ptr(),
                        name.as_ptr(),
                        std::ptr::null(),
                    );
                    r |= (api.fido_cred_set_extensions)(cred, FIDO_EXT_HMAC_SECRET);
                    // Com PIN a verificação já está implícita; sem PIN, a
                    // chave verifica sozinha (biometria).
                    if pin.is_none() {
                        r |= (api.fido_cred_set_uv)(cred, FIDO_OPT_TRUE);
                    }
                    if r != FIDO_OK {
                        (api.fido_cred_free)(&mut cred);
                        return Err(FidoError::Other("parâmetros da credencial".into()));
                    }
                    let r = (api.fido_dev_make_cred)(dev, cred, pin_ptr(&pin));
                    let out = if r == FIDO_OK {
                        let id = bytes((api.fido_cred_id_ptr)(cred), (api.fido_cred_id_len)(cred));
                        let raw = bytes((api.fido_cred_authdata_ptr)(cred), (api.fido_cred_authdata_len)(cred));
                        let auth_data = unwrap_cbor_bytes(&raw).map(<[u8]>::to_vec).unwrap_or(raw);
                        Ok(NewCredential { credential_id: id, auth_data })
                    } else {
                        Err(Self::error(api, r))
                    };
                    (api.fido_cred_free)(&mut cred);
                    out
                }
            })?;
            match r {
                Ok(c) => return Ok(c),
                Err(e @ FidoError::NoHmacSecret) => last = e,
                Err(e) => return Err(e),
            }
        }
        Err(last)
    }

    fn get_assertion(&self, req: &GetAssertion) -> Result<Assertion, FidoError> {
        let api = self.api()?;
        let paths = Self::paths(api);
        if paths.is_empty() {
            return Err(FidoError::NoDevice);
        }
        let rp = cstring(&req.rp_id)?;
        let pin = pin(&req.pin)?;
        let mut last = FidoError::NoCredential;
        for path in &paths {
            let r = Self::with_device(api, path, |dev| {
                // SAFETY: asserção criada, usada e liberada aqui.
                unsafe {
                    let mut a = (api.fido_assert_new)();
                    let h = &req.client_data_hash;
                    let mut r = (api.fido_assert_set_rp)(a, rp.as_ptr());
                    r |= (api.fido_assert_set_clientdata_hash)(a, h.as_ptr(), h.len());
                    for id in &req.allow {
                        r |= (api.fido_assert_allow_cred)(a, id.as_ptr(), id.len());
                    }
                    if let Some(salt) = &req.hmac_salt {
                        r |= (api.fido_assert_set_extensions)(a, FIDO_EXT_HMAC_SECRET);
                        r |= (api.fido_assert_set_hmac_salt)(a, salt.as_ptr(), salt.len());
                    }
                    if pin.is_none() {
                        r |= (api.fido_assert_set_uv)(a, FIDO_OPT_TRUE);
                    }
                    if r != FIDO_OK {
                        (api.fido_assert_free)(&mut a);
                        return Err(FidoError::Other("parâmetros da asserção".into()));
                    }
                    let r = (api.fido_dev_get_assert)(dev, a, pin_ptr(&pin));
                    let out = if r != FIDO_OK {
                        Err(Self::error(api, r))
                    } else if (api.fido_assert_count)(a) == 0 {
                        Err(FidoError::NoCredential)
                    } else {
                        let raw = bytes((api.fido_assert_authdata_ptr)(a, 0), (api.fido_assert_authdata_len)(a, 0));
                        let secret =
                            bytes((api.fido_assert_hmac_secret_ptr)(a, 0), (api.fido_assert_hmac_secret_len)(a, 0));
                        let user = bytes((api.fido_assert_user_id_ptr)(a, 0), (api.fido_assert_user_id_len)(a, 0));
                        Ok(Assertion {
                            credential_id: bytes((api.fido_assert_id_ptr)(a, 0), (api.fido_assert_id_len)(a, 0)),
                            auth_data: unwrap_cbor_bytes(&raw).map(<[u8]>::to_vec).unwrap_or(raw),
                            signature: bytes((api.fido_assert_sig_ptr)(a, 0), (api.fido_assert_sig_len)(a, 0)),
                            hmac_secret: (!secret.is_empty()).then(|| Zeroizing::new(secret)),
                            user_id: (!user.is_empty()).then_some(user),
                        })
                    };
                    (api.fido_assert_free)(&mut a);
                    out
                }
            })?;
            match r {
                Ok(a) => return Ok(a),
                // A credencial pode estar em outra chave conectada.
                Err(e @ FidoError::NoCredential) => last = e,
                Err(e) => return Err(e),
            }
        }
        Err(last)
    }
}
