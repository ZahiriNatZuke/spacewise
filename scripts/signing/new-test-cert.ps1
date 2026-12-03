# Creates a self-signed code-signing certificate in CurrentUser\My for LOCAL tests only (T35).
# Never exported, never in the repo or CI. Prints only the thumbprint.
$cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Spacewise Local Test' `
  -CertStoreLocation Cert:\CurrentUser\My -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 `
  -NotAfter (Get-Date).AddMonths(6)
Write-Host "Thumbprint: $($cert.Thumbprint)"
Write-Host 'Use: $env:SPACEWISE_SIGN_MODE="test"; $env:SPACEWISE_TEST_CERT_THUMBPRINT="<thumbprint>"'
