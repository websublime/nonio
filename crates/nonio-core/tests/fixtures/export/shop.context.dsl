workspace "Who uses the shop and what does it talk to?" "Exported by nonio from a checked map; tags say what proves each part." {
    model {
        shopper = person "Shopper" "Someone who buys from the shop." {
            tags "nonio:text"
        }
        stripe = softwareSystem "Stripe" "" {
            tags "External" "nonio:text"
        }
        resend = softwareSystem "Resend" "" {
            tags "External" "nonio:text"
        }
        shop = softwareSystem "Shop" "Sells and stocks goods." {
            tags "nonio:text"
        }
        shopper -> shop "browses and buys" {
            tags "nonio:text"
        }
        shop -> stripe "takes payments" {
            tags "nonio:fact"
        }
        shop -> resend "sends receipts" {
            tags "nonio:fact"
        }
    }
    views {
        systemContext shop "shop_context" {
            include *
            autolayout lr
        }
        styles {
            element "Database" {
                shape cylinder
            }
            relationship "nonio:text" {
                style dashed
            }
        }
    }
}
