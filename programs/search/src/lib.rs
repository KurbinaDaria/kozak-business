use anchor_lang::prelude::*;
use anchor_spl::token_2022::Token2022;
use anchor_spl::token_interface::{Mint, TokenAccount};

declare_id!("Srch1111111111111111111111111111111111111111");

/// Search Program
///
/// Allows players to search for resources with a 60-second cooldown.
/// Each search yields 3 random resources from the 6 available types.
/// Uses on-chain pseudo-randomness from slot, timestamp, and player key.
///
/// Minting and timestamp updates are done via CPI to resource_manager,
/// ensuring proper PDA authority and account ownership.
#[program]
pub mod search {
    use super::*;

    /// Search for resources. Enforces 60-second cooldown between searches.
    /// Mints 3 random resource tokens to the player via CPI to resource_manager.
    /// Updates player's last_search_timestamp via CPI to resource_manager.
    pub fn search_resources(ctx: Context<SearchResources>) -> Result<()> {
        let clock = Clock::get()?;
        let current_timestamp = clock.unix_timestamp;

        // Verify cooldown (also enforced in resource_manager, but check here for better UX)
        let player = &ctx.accounts.player;
        require!(
            current_timestamp - player.last_search_timestamp >= 60,
            SearchError::SearchCooldown
        );

        // Update player timestamp via CPI to resource_manager
        let search_seeds = &[
            b"search_authority".as_ref(),
            &[ctx.bumps.search_authority],
        ];
        let signer_seeds = &[&search_seeds[..]];

        let update_ctx = CpiContext::new_with_signer(
            ctx.accounts.resource_manager_program.to_account_info(),
            resource_manager::cpi::accounts::UpdateSearchTimestamp {
                player: ctx.accounts.player.to_account_info(),
                owner: ctx.accounts.owner.to_account_info(),
                caller_authority: ctx.accounts.search_authority.to_account_info(),
            },
            signer_seeds,
        );
        resource_manager::cpi::update_search_timestamp(update_ctx)?;

        // Generate pseudo-random resource indices
        let seed = generate_random_seed(
            clock.slot,
            current_timestamp,
            ctx.accounts.owner.key(),
        );

        // Mint 3 random resources via CPI to resource_manager
        for i in 0..3u64 {
            let resource_index = ((seed >> (i * 8)) % 6) as u8;

            // remaining_accounts format: [mint_0, ata_0, mint_1, ata_1, ...]
            let mint_account = &ctx.remaining_accounts[resource_index as usize * 2];
            let token_account = &ctx.remaining_accounts[resource_index as usize * 2 + 1];

            let mint_ctx = CpiContext::new_with_signer(
                ctx.accounts.resource_manager_program.to_account_info(),
                resource_manager::cpi::accounts::MintResource {
                    game_config: ctx.accounts.game_config.to_account_info(),
                    resource_mint: mint_account.clone(),
                    player_token_account: token_account.clone(),
                    caller_authority: ctx.accounts.search_authority.to_account_info(),
                    token_program: ctx.accounts.token_2022_program.to_account_info(),
                },
                signer_seeds,
            );

            resource_manager::cpi::mint_resource(mint_ctx, resource_index, 1)?;

            msg!("Found resource index {} (iteration {})", resource_index, i);
        }

        msg!("Search complete! Found 3 resources.");
        Ok(())
    }
}

/// Generates a pseudo-random u64 from on-chain data.
/// Uses slot number, timestamp, and player public key for entropy.
fn generate_random_seed(slot: u64, timestamp: i64, player_key: Pubkey) -> u64 {
    let mut seed: u64 = slot;
    seed = seed.wrapping_mul(6364136223846793005);
    seed = seed.wrapping_add(timestamp as u64);
    let key_bytes = player_key.to_bytes();
    for i in 0..8 {
        seed ^= (key_bytes[i] as u64) << (i * 8);
    }
    seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
    seed
}

// ===== Accounts =====

#[derive(Accounts)]
pub struct SearchResources<'info> {
    /// Player PDA (owned by resource_manager, mutated via CPI)
    #[account(
        mut,
        seeds = [b"player", owner.key().as_ref()],
        bump = player.bump,
        has_one = owner,
        seeds::program = resource_manager::ID
    )]
    pub player: Account<'info, resource_manager::Player>,

    /// Game configuration PDA (owned by resource_manager)
    #[account(
        seeds = [b"game_config"],
        bump = game_config.bump,
        seeds::program = resource_manager::ID
    )]
    pub game_config: Account<'info, resource_manager::GameConfig>,

    /// Player wallet — must sign to authorize search
    #[account(mut)]
    pub owner: Signer<'info>,

    /// CHECK: Search program PDA authority for CPI signing
    #[account(
        seeds = [b"search_authority"],
        bump
    )]
    pub search_authority: AccountInfo<'info>,

    /// Resource Manager program for CPI calls
    /// CHECK: Validated by program ID
    #[account(address = resource_manager::ID)]
    pub resource_manager_program: AccountInfo<'info>,

    pub token_2022_program: Program<'info, Token2022>,
    // remaining_accounts: all 6 resource mints + 6 token accounts (12 accounts total)
    // Format: [wood_mint, wood_ata, iron_mint, iron_ata, gold_mint, gold_ata,
    //          leather_mint, leather_ata, stone_mint, stone_ata, diamond_mint, diamond_ata]
}

// ===== Errors =====

#[error_code]
pub enum SearchError {
    #[msg("Search cooldown: must wait 60 seconds between searches.")]
    SearchCooldown,
}
