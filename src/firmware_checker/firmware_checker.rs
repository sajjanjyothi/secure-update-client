use anyhow::Result;
use std::process::Command;
use std::io::{ Read, Write};
use base64;
use std::fs::File;
use openssl::pkey::PKey;
use openssl::sign::Verifier;
use log::{info, error};
use serde::{Deserialize, Serialize};
use serde_json;
use openssl::encrypt::Encrypter;
use openssl::rsa::Padding;
use sysinfo::System;


const PUBLIC_KEY_FILE :&str= "public.pem";
const SOFTWARE_DOWNLOAD_PATH:&str = "/tmp/software.bin";
const SOFTWARE_SIGNATURE_PATH:&str = "/tmp/software.sig";

#[derive(Serialize, Deserialize, Debug)]
struct ImageRequest {
    deviceID: String
}

#[derive(Serialize, Deserialize, Debug)]
struct SystemInfo {
    device_id: String,
    cpu_usage: f32,
    memory_usage: u64,
}

pub  async fn check_firmware (updater_url: String, device_id: String) -> Result<()> {
    info!("Checking firmware from {}", updater_url);
    let mut public_key_file = File::open(PUBLIC_KEY_FILE)?;
    let mut public_key_bytes = Vec::new();
    public_key_file.read_to_end(&mut public_key_bytes)?;
    let public_key: PKey<openssl::pkey::Public> = PKey::public_key_from_pem(&public_key_bytes)?;
    let mut request = ImageRequest {
        deviceID: device_id.clone(), //TODO replace it with real device id once we have it
    };

    let client = reqwest::Client::new();
    let result  = File::open(SOFTWARE_SIGNATURE_PATH);
    let mut existing_signature = String::new();
    if result.is_ok() {
        let mut f = result.unwrap(); 
        f.read_to_string(&mut existing_signature)?;
    }
    let body = serde_json::to_string(&request)?;
    let mut encrypter = Encrypter::new(&public_key)?;
    encrypter.set_rsa_padding(Padding::PKCS1)?;
    let buffer_len = encrypter.encrypt_len(&body.as_bytes())?;
    let mut encrypted = vec![0; buffer_len];
    // Encrypt and truncate the buffer
    let encrypted_len = encrypter.encrypt(&body.as_bytes(), &mut encrypted).unwrap();
    encrypted.truncate(encrypted_len);

    let sys_info = get_system_info().await?;
    let health_data = serde_json::to_string(&sys_info)?;
    let encoded_data = base64::encode(health_data);
    // let response = reqwest::get(updater_url+"?deviceID=test").await?;
    let result = client.post(updater_url.clone()+"?deviceID="+device_id.as_str())
        .header("X-image-signature", existing_signature)
        .header("X-B", encoded_data)
        .body(encrypted)
        .send()
        .await;
    match result {
        Ok(response) => process_firmware_update_response(response,&public_key).await?,
        Err(e) => {
            error!("Failed to get firmware : {}", e);
            return Ok(())
        }
    }
    Ok(())
}

async fn process_firmware_update_response(response: reqwest::Response,public_key :&openssl::pkey::PKeyRef<openssl::pkey::Public>) -> Result<()> {
    if response.status().as_u16() == reqwest::StatusCode::NOT_MODIFIED.as_u16() {
        info!("=======Firmware is up to date==========");
        return Ok(());
    }
    if response.status() != reqwest::StatusCode::OK {
        error!("Failed to get firmware : {}", response.status());
        return Ok(());
    }
    let signature:String = response.headers().get("X-image-signature").unwrap().to_str().unwrap().to_string();
    let text = response.bytes().await?;
    let result = check_firmware_signature(&text, signature.clone(),public_key).await;
    match result {
        Ok(_) => {
            println!("Firmware signature is valid, ok to do update");
            let mut f = File::create(SOFTWARE_DOWNLOAD_PATH)?;
            f.write_all(&text)?;
            info!("software {}",String::from_utf8_lossy(&text));

            //write signature file as well
            let mut f = File::create(SOFTWARE_SIGNATURE_PATH)?;
            f.write_all(signature.as_bytes())?;
            let update_result  = do_software_update().await;
            match update_result {
                Ok(_) => info!("Software update successful"),
                Err(e) => {
                    //remove signature file
                    std::fs::remove_file(SOFTWARE_SIGNATURE_PATH)?;
                    error!("Software update failed: {}", e)
                }
            }
        },
        Err(e) => error!("Firmware signature is invalid, not ok to do update")
    }
    Ok(())
}

async fn check_firmware_signature(data:&[u8], signature:String, public_key :&openssl::pkey::PKeyRef<openssl::pkey::Public>) -> Result<()> {
    let signature_bytes = base64::decode(signature)?;
    let mut verifier = Verifier::new(openssl::hash::MessageDigest::sha256(),public_key)?;
    verifier.update(data)?;
    let result = verifier.verify(&signature_bytes);
    match result {
        Ok(checked) => {
            if checked {
                info!("Firmware signature is valid");
            } else {
                return Err(anyhow::anyhow!("Firmware signature is invalid"));
            }
        },
        Err(_) => return Err(anyhow::anyhow!("Firmware signature check failed"))
    }
    Ok(())
}

async fn do_software_update() -> Result<()> {
    info!("Updating software");
    #[cfg(feature = "debian")]{
        Command::new("dpkg")
            .arg("-i")
            .arg(SOFTWARE_DOWNLOAD_PATH)
            .output()?;
    }
    #[cfg(feature = "openwrt")]{
        Command::new("sysupgrade")
        .arg("--force")
        .arg(SOFTWARE_DOWNLOAD_PATH)
        .output()?;
    }
    #[cfg(not(any(feature = "debian", feature = "openwrt")))]{
        error!("No supported firmware update found - just passing success");
        return Ok(());
    }
    Ok(())
}

async fn get_system_info() -> Result<SystemInfo> {
    let mut system = System::new_all();
    system.refresh_all();
    let cpu_usage = system.global_cpu_usage();
    let memory_usage = system.free_memory();
    let device_id = "test1".to_string(); //TODO replace it with real device id once we have it
    Ok(SystemInfo {
        device_id,
        cpu_usage,
        memory_usage,
    })
}