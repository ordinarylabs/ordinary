# import json

logger.info("after second json")

def main(params, claims):
    logger.info("hello!")
    logger.info("params: " + json.dumps(params) + ", claims: " + json.dumps(claims))
    return params.post_uuid
