use cloud_terrastodon_auth::decode_jwt;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use facet_value::Value;
use std::io::Read;

/// Decode a JWT and print its header and claims as JSON.
#[derive(Facet, Debug, Clone)]
pub struct JwtDecodeArgs {
    /// JWT string or '-' to read from stdin
    #[facet(figue::positional)]
    pub input: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct DecodedJwtOutput {
    pub header: Value,
    pub claims: Value,
    pub signature: String,
}

impl JwtDecodeArgs {
    pub async fn invoke(self, _cancellation: &CancellationScope) -> Result<()> {
        let token = read_token(&self.input)?;
        let decoded = decode_token_to_output(&token)?;
        facet_json::to_writer_std_pretty(std::io::stdout(), &decoded)
            .wrap_err("writing decoded JWT output")?;
        println!();
        Ok(())
    }
}

impl Operation for JwtDecodeArgs {
    type Subspace = SingleActionSubspace;
    type Output = DecodedJwtOutput;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[])
    }

    fn invoke<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            eyre::ensure!(
                self.input != "-",
                "reading from stdin is not supported for non-interactive operation invocation"
            );
            let token = normalize_token(self.input)?;
            decode_token_to_output(&token)
        })
    }
}

cloud_terrastodon_registry::register_thing!(JwtDecodeArgs);

cloud_terrastodon_registry::register_operation!(
    JwtDecodeArgs,
    cli {
        ask_by_default: true,
    },
);

fn read_token(input: &str) -> Result<String> {
    let token = if input == "-" {
        let mut stdin_buf = String::new();
        std::io::stdin().read_to_string(&mut stdin_buf)?;
        stdin_buf
    } else {
        input.to_string()
    };

    normalize_token(token)
}

fn normalize_token(token: String) -> Result<String> {
    let token = token.trim().to_string();
    eyre::ensure!(!token.is_empty(), "JWT input was empty");
    Ok(token)
}

fn decode_token_to_output(token: &str) -> Result<DecodedJwtOutput> {
    let decoded = decode_jwt(token)?;
    Ok(DecodedJwtOutput {
        header: facet_json::from_str(&decoded.header_json)?,
        claims: facet_json::from_str(&decoded.claims_json)?,
        signature: decoded.signature,
    })
}

#[cfg(test)]
mod tests {
    use super::decode_token_to_output;
    use base64::Engine;
    use base64::prelude::BASE64_URL_SAFE_NO_PAD;

    #[test]
    fn decodes_header_claims_and_signature() -> eyre::Result<()> {
        let token = format!(
            "{}.{}.{}",
            BASE64_URL_SAFE_NO_PAD.encode(r#"{"alg":"none","typ":"JWT"}"#),
            BASE64_URL_SAFE_NO_PAD.encode(r#"{"sub":"alice","roles":["reader"]}"#),
            "signature-segment"
        );

        let decoded = decode_token_to_output(&token)?;

        assert_eq!(
            facet_json::to_string(&decoded.header)?,
            r#"{"alg":"none","typ":"JWT"}"#
        );
        assert_eq!(
            facet_json::to_string(&decoded.claims)?,
            r#"{"sub":"alice","roles":["reader"]}"#
        );
        assert_eq!(decoded.signature, "signature-segment");
        Ok(())
    }
}
