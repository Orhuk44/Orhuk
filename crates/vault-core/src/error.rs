use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("mot de passe maître incorrect ou coffre corrompu")]
    BadPassword,
    #[error("code 2FA incorrect")]
    BadTotp,
    #[error("format de coffre invalide : {0}")]
    Format(String),
    #[error("erreur de chiffrement")]
    Crypto,
    #[error("import impossible : {0}")]
    Import(String),
    #[error("entrée introuvable")]
    NotFound,
    #[error("paramètre invalide : {0}")]
    Invalid(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
