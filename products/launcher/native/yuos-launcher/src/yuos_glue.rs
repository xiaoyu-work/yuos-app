// SPDX-License-Identifier: GPL-3.0-only

pub fn ask_yu(query: &str) -> Result<(), yuos_sdk::ask_yu::LaunchError> {
    yuos_sdk::ask_yu::launch_query(query)
}
